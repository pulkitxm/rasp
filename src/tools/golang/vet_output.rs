use super::is_go;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    pub(super) position: String,
    pub(super) message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Nothing {
    NoPackages,
    NoModule,
    MissingEmbed(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Output {
    pub(super) json: String,
    pub(super) errors: Vec<Placed>,
    pub(super) unplaced: Vec<String>,
    pub(super) not_downloaded: Option<String>,
    pub(super) nothing: Option<Nothing>,
    pub(super) reached_packages: bool,
}

const NOT_DOWNLOADED: [&str; 3] = [
    "GOPROXY=off",
    "GOTOOLCHAIN=local",
    "running go mod download",
];

pub(super) fn is_not_downloaded(message: &str) -> bool {
    NOT_DOWNLOADED.iter().any(|sign| message.contains(sign))
}

pub(super) fn is_outside_workspace(message: &str) -> bool {
    message.contains("go.work") && message.contains("does not contain modules listed")
}

fn is_noise(line: &str) -> bool {
    line.trim().is_empty()
        || [
            "exit status ",
            "go: warning: ",
            "go: finding ",
            "go: downloading ",
        ]
        .iter()
        .any(|start| line.starts_with(start))
}

fn placed(line: &str) -> Option<Placed> {
    line.match_indices(": ").find_map(|(at, _)| {
        let (position, message) = line.split_at(at);
        let mut parts = position.rsplitn(3, ':');
        let numbered =
            parts.next()?.parse::<usize>().is_ok() && parts.next()?.parse::<usize>().is_ok();
        (numbered && is_go(parts.next()?)).then(|| Placed {
            position: position.to_owned(),
            message: message.trim_start_matches(": ").to_owned(),
        })
    })
}

fn joined(first: &str, more: &[&str]) -> String {
    let mut text = first
        .trim_end_matches("to add it:")
        .trim_end_matches("to add:")
        .trim_end_matches([' ', ';'])
        .to_owned();
    if text.len() < first.len()
        && let Some(command) = more.first()
    {
        return format!("{text}; run `{}`", command.trim());
    }
    for line in more {
        text.push_str(if text.ends_with(':') { " " } else { "; " });
        text.push_str(line.trim());
    }
    text
}

pub(super) fn read(stdout: &str, stderr: &str) -> Output {
    let mut output = Output::default();
    let mut inside = false;
    let mut said: Vec<Vec<&str>> = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if inside || line.starts_with('{') {
            output.json.push_str(line);
            output.json.push('\n');
            inside = if inside {
                !line.starts_with('}')
            } else {
                !line.trim_end().ends_with('}')
            };
        } else if line.starts_with('#') {
            output.reached_packages = true;
        } else if line == "no packages to vet" {
            output.nothing = Some(Nothing::NoPackages);
        } else if !is_noise(line) {
            match said.last_mut().filter(|last| {
                line.starts_with(['\t', ' ']) || last.last().is_some_and(|line| line.ends_with(':'))
            }) {
                Some(last) => last.push(line),
                None => said.push(vec![line]),
            }
        }
    }
    output.reached_packages |= !output.json.is_empty();
    for block in said {
        let Some((first, more)) = block.split_first() else {
            continue;
        };
        let text = joined(first.strip_prefix("vet: ").unwrap_or(first), more);
        if is_not_downloaded(&text) {
            _ = output.not_downloaded.get_or_insert(text);
        } else if text.contains("missing module declaration") {
            output.nothing = Some(Nothing::NoModule);
        } else if let Some(error) = placed(&text) {
            if error.message.starts_with("pattern ") && error.message.contains("no matching files")
            {
                output.nothing = Some(Nothing::MissingEmbed(text));
                continue;
            }
            if !output.errors.contains(&error) {
                output.errors.push(error);
            }
        } else {
            output.unplaced.push(if first.starts_with("package ") {
                text
            } else {
                crate::tools::message::message(&block.join("\n"))
            });
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{Nothing, Output, Placed, is_outside_workspace, read};

    fn errors(output: &Output) -> Vec<(&str, &str)> {
        output
            .errors
            .iter()
            .map(|Placed { position, message }| (position.as_str(), message.as_str()))
            .collect()
    }

    #[test]
    fn a_clean_package_does_not_swallow_the_errors_of_the_others() {
        let output = read(
            "{}\n",
            "# example.com/mix/b\nvet: b/b.go:3:23: undefined: undefinedx\n# example.com/mix/c\nvet: c/c.go:6:11: cannot use T{} as I value: wrong type for method M)\n\t\thave M()\n\t\twant M(int)\n",
        );
        assert_eq!(output.json, "{}\n");
        assert_eq!(
            errors(&output),
            [
                ("b/b.go:3:23", "undefined: undefinedx"),
                (
                    "c/c.go:6:11",
                    "cannot use T{} as I value: wrong type for method M); have M(); want M(int)"
                ),
            ]
        );
        assert_eq!(output.unplaced, [""; 0]);
        assert!(output.reached_packages);
    }

    #[test]
    fn a_report_over_several_lines_stays_whole() {
        let report = "{\n\t\"a\": {\n\t\t\"printf\": []\n\t}\n}\n";
        let output = read("", &format!("# a\n{report}# b\n{{}}\n"));
        assert_eq!(output.json, format!("{report}{{}}\n"));
    }

    #[test]
    fn an_error_in_an_imported_package_has_no_prefix() {
        let output = read(
            "",
            "# example.com/dep/d\nd/d.go:3:9: undefined: undefinedy\n",
        );
        assert_eq!(errors(&output), [("d/d.go:3:9", "undefined: undefinedy")]);
    }

    #[test]
    fn an_import_that_no_download_brings_is_an_error_at_its_place() {
        let output = read(
            "",
            "a.go:3:8: no required module provides package github.com/nope/x; to add it:\n\tgo get github.com/nope/x\n",
        );
        assert_eq!(
            errors(&output),
            [(
                "a.go:3:8",
                "no required module provides package github.com/nope/x; run `go get github.com/nope/x`"
            )]
        );
        assert_eq!(output.not_downloaded, None);
        assert!(!output.reached_packages);
        let output = read(
            "",
            "a.go:3:8: package fmtt is not in std (/usr/local/go/src/fmtt)\n",
        );
        assert_eq!(output.errors.len(), 1);
    }

    #[test]
    fn a_module_that_go_must_fetch_is_not_downloaded() {
        let output = read(
            "",
            "go: downloading github.com/a/x v1.0.0\na.go:3:8: github.com/a/x@v1.0.0: module lookup disabled by GOPROXY=off\n",
        );
        assert_eq!(
            output.not_downloaded.as_deref(),
            Some("a.go:3:8: github.com/a/x@v1.0.0: module lookup disabled by GOPROXY=off")
        );
        assert_eq!(errors(&output), []);
        let toolchain = "go: go.mod requires go >= 1.99 (running go 1.22.0; GOTOOLCHAIN=local)\n";
        assert!(read("", toolchain).not_downloaded.is_some());
    }

    #[test]
    fn a_module_go_cannot_enter_says_which_kind_it_is() {
        let empty = "go: warning: \"./...\" matched no packages\nno packages to vet\n";
        assert_eq!(read("", empty).nothing, Some(Nothing::NoPackages));
        let fence = "go: error reading go.mod: missing module declaration. To specify the module path:\n\tgo mod edit -module=example.com/mod\n";
        assert_eq!(read("", fence).nothing, Some(Nothing::NoModule));
        let outside = "pattern ./...: directory prefix . does not contain modules listed in go.work or their selected dependencies\n";
        assert!(is_outside_workspace(outside));
        let cycle =
            "package a\n\timports b from a.go\n\timports a from b.go: import cycle not allowed\n";
        assert_eq!(
            read("", cycle).unplaced,
            ["package a; imports b from a.go; imports a from b.go: import cycle not allowed"]
        );
    }

    #[test]
    fn a_broken_go_mod_says_what_is_wrong_with_it() {
        let output = read(
            "",
            "go: errors parsing go.mod:\ngo.mod:4: unknown directive: garbage\n",
        );
        assert_eq!(
            output.unplaced,
            ["go: errors parsing go.mod: go.mod:4: unknown directive: garbage"]
        );
    }

    #[test]
    fn files_that_are_not_built_yet_are_no_mistake_in_the_code() {
        let line = "a.go:5:12: pattern dist/x.txt: no matching files found";
        assert_eq!(
            read("", line).nothing,
            Some(Nothing::MissingEmbed(line.to_owned()))
        );
    }

    #[test]
    fn windows_paths_keep_their_drive_and_separators() {
        let output = read(
            "",
            "vet: .\\s.go:3:9: expected ')', found '{'\r\nC:\\work\\a b\\d.go:7:2: undefined: x\r\n",
        );
        assert_eq!(
            errors(&output),
            [
                (".\\s.go:3:9", "expected ')', found '{'"),
                ("C:\\work\\a b\\d.go:7:2", "undefined: x"),
            ]
        );
    }
}
