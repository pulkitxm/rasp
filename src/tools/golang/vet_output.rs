use std::collections::BTreeMap;

use super::is_go;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    pub(super) file: String,
    pub(super) line: usize,
    pub(super) column: usize,
    pub(super) message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Missing {
    Module,
    Toolchain,
    Embedded,
    System,
    CLibrary,
}

impl Missing {
    pub(super) fn of(message: &str) -> Option<Self> {
        let has = |sign: &str| message.contains(sign);
        if has("GOTOOLCHAIN=local") || is_for_a_newer_go(message) {
            Some(Self::Toolchain)
        } else if is_not_downloaded(message) {
            Some(Self::Module)
        } else if has("pattern ") && has("no matching files found") {
            Some(Self::Embedded)
        } else if has("build constraints exclude all Go files") {
            Some(Self::System)
        } else if has("the pkg-config search path")
            || has("executable file not found")
            || (has(": fatal error: ")
                && (has("No such file or directory") || has("file not found")))
        {
            Some(Self::CLibrary)
        } else {
            None
        }
    }

    pub(super) const fn reason(self) -> &'static str {
        match self {
            Self::Module => "waiting for `go mod download`",
            Self::Toolchain => "waiting for a newer Go",
            Self::Embedded => "waiting for the files that go:embed names",
            Self::System => "in a package that needs Go files of another system",
            Self::CLibrary => "waiting for a C library or compiler",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Broken {
    pub(super) why: &'static str,
    pub(super) spreads: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Output {
    pub(super) json: String,
    pub(super) errors: Vec<Placed>,
    pub(super) problems: Vec<String>,
    pub(super) missing: BTreeMap<Missing, String>,
    pub(super) broken: BTreeMap<String, Broken>,
    pub(super) no_packages: bool,
    pub(super) no_module: bool,
    pub(super) reached_packages: bool,
}

const NOT_DOWNLOADED: [&str; 3] = [
    "GOPROXY=off",
    "GOTOOLCHAIN=local",
    "running go mod download",
];

const NEWER_DIRECTIVES: [&str; 4] = ["godebug", "ignore", "tool", "toolchain"];

fn is_for_a_newer_go(message: &str) -> bool {
    let has_patch = |version: &str| {
        let parts: Vec<&str> = version.split('.').collect();
        parts.len() == 3 && parts.iter().all(|part| part.parse::<u32>().is_ok())
    };
    let version = message
        .strip_suffix("': must match format 1.23")
        .and_then(|start| start.rsplit_once("invalid go version '"));
    let directive = [": unknown directive: ", ": unknown block type: "]
        .iter()
        .find_map(|sign| message.rsplit_once(sign));
    version.is_some_and(|(_, version)| has_patch(version))
        || directive.is_some_and(|(_, name)| NEWER_DIRECTIVES.contains(&name))
}

pub(super) fn is_not_downloaded(message: &str) -> bool {
    NOT_DOWNLOADED.iter().any(|sign| message.contains(sign))
}

pub(super) fn too_old_go(message: &str) -> Option<&str> {
    let (_, rest) = message.split_once("(running go ")?;
    let (version, _) = rest.split_once("; GOTOOLCHAIN=local)")?;
    Some(version)
}

pub(super) fn knows_no_fields(message: &str) -> bool {
    message.contains("invalid boolean value") && message.contains("for -json")
}

pub(super) fn is_outside_workspace(message: &str) -> bool {
    message.contains("go.work") && message.contains("does not contain modules listed")
}

fn is_snippet(line: &str) -> bool {
    let rest = line
        .trim_start()
        .trim_start_matches(|c: char| c.is_ascii_digit());
    rest.len() < line.len() && rest.trim_start().starts_with("| ")
}

const NOISE: [&str; 7] = [
    "exit status ",
    "go: warning: ",
    "go: finding ",
    "go: downloading ",
    "In file included from ",
    "compilation terminated.",
    "too many errors",
];

fn is_noise(line: &str) -> bool {
    line.trim().is_empty()
        || is_snippet(line)
        || (line.starts_with(' ') && line.trim_start().starts_with("from "))
        || NOISE.iter().any(|start| line.starts_with(start))
        || (line.ends_with(':') && (line.contains(": In ") || line.contains(": At top level")))
        || line.ends_with(" generated.")
}

const FILES_WITHOUT_GO: [&str; 13] = [
    ".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".m", ".mm", ".s", ".S", ".mod", ".sum", ".work",
];

pub(super) fn place(position: &str) -> Option<(&str, usize, usize)> {
    let (rest, last) = position.rsplit_once(':')?;
    let last = last.parse().ok()?;
    match rest.rsplit_once(':') {
        Some((file, line)) if line.parse::<usize>().is_ok() => {
            Some((file, line.parse().ok()?, last))
        }
        _ => Some((rest, last, 1)),
    }
}

fn placed(line: &str) -> Option<Placed> {
    let (at, _) = line.match_indices(": ").find(|(at, _)| {
        line.get(..*at)
            .and_then(place)
            .is_some_and(|(file, _, _)| is_go(file) || is_named_by_go(file))
    })?;
    let (position, message) = line.split_at(at);
    let (file, line, column) = place(position)?;
    Some(Placed {
        file: file.to_owned(),
        line,
        column,
        message: message.trim_start_matches(": ").to_owned(),
    })
}

fn is_named_by_go(file: &str) -> bool {
    !file.contains(": ")
        && !file.contains(' ')
        && file.contains('.')
        && !FILES_WITHOUT_GO.iter().any(|end| file.ends_with(end))
        && !file.ends_with("modules.txt")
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

fn remedy<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let command = lines.iter().position(|line| line.ends_with(", run:"))? + 1;
    lines.get(command).map(|line| line.trim())
}

#[derive(Debug, Default, Clone)]
struct Section {
    package: Option<String>,
    is_told_by_vet: bool,
    is_one_message: bool,
}

struct Block<'a> {
    section: Section,
    lines: Vec<&'a str>,
}

fn blocks<'a>(stdout: &'a str, stderr: &'a str, output: &mut Output) -> Vec<Block<'a>> {
    let mut inside = false;
    let mut section = Section::default();
    let mut blocks: Vec<Block<'a>> = Vec::new();
    let mut is_new = true;
    for line in stdout.lines().chain(stderr.lines()) {
        if inside || line.starts_with('{') {
            output.json.push_str(line);
            output.json.push('\n');
            inside = if inside {
                !line.starts_with('}')
            } else {
                !line.trim_end().ends_with('}')
            };
        } else if let Some(name) = line.strip_prefix("# ") {
            output.reached_packages = true;
            is_new = true;
            if name.starts_with("[pkg-config") {
                section.is_one_message = true;
            } else if name.starts_with('[') {
                section.is_told_by_vet = true;
            } else {
                section = Section {
                    package: Some(name.trim_end().to_owned()),
                    ..Section::default()
                };
            }
        } else if line == "no packages to vet" {
            output.no_packages = true;
        } else if !is_noise(line) {
            let continued = |last: &Block<'_>| {
                line.starts_with(['\t', ' '])
                    || last.section.is_one_message
                    || last.lines.last().is_some_and(|line| line.ends_with(':'))
            };
            match blocks.last_mut().filter(|last| !is_new && continued(last)) {
                Some(last) => last.lines.push(line),
                None => blocks.push(Block {
                    section: section.clone(),
                    lines: vec![line],
                }),
            }
            is_new = false;
        }
    }
    output.reached_packages |= !output.json.is_empty();
    blocks
}

const FROM_C: [&str; 3] = ["fatal error: ", "error: ", "warning: "];
const NO_ERROR: [&str; 3] = [": warning: ", ": note: ", ": too many errors"];

pub(super) const NOT_COMPILED: &str = "in a package that does not compile";

fn told_by_vet(line: &str) -> Option<&str> {
    line.strip_prefix("vet: ")
        .or_else(|| line.strip_prefix("vet.exe: "))
}

pub(super) fn read(stdout: &str, stderr: &str) -> Output {
    let mut output = Output::default();
    for Block { section, lines } in blocks(stdout, stderr, &mut output) {
        let Some((first, more)) = lines.split_first() else {
            continue;
        };
        if NO_ERROR.iter().any(|sign| {
            first
                .split_once(sign)
                .is_some_and(|(position, _)| place(position).is_some())
        }) || first.ends_with(": too many errors")
        {
            continue;
        }
        let from_vet = told_by_vet(first);
        let plain = from_vet.unwrap_or(first);
        let text = more
            .iter()
            .map(|line| line.trim())
            .find(|line| first.starts_with("package ") && placed(line).is_some())
            .map_or_else(|| joined(plain, more), str::to_owned);
        let mut why = NOT_COMPILED;
        if text.contains("missing module declaration") {
            output.no_module = true;
        } else if let Some(missing) = Missing::of(&text) {
            why = missing.reason();
            let line = if section.is_one_message {
                plain.trim_end_matches('.').to_owned()
            } else {
                text
            };
            _ = output.missing.entry(missing).or_insert(line);
        } else if let Some(mut error) = placed(&text) {
            if let Some(start) = FROM_C
                .iter()
                .find(|start| error.message.starts_with(**start))
                && let Some(told) = placed(plain)
            {
                told.message
                    .trim_start_matches(start)
                    .clone_into(&mut error.message);
            }
            if !output.errors.contains(&error) {
                output.errors.push(error);
            }
        } else {
            let text = if first.starts_with("package ") {
                text
            } else {
                crate::tools::message::message(&lines.join("\n"))
            };
            let text = remedy(more)
                .filter(|remedy| !text.contains(remedy))
                .map_or_else(|| text.clone(), |remedy| format!("{text}; run `{remedy}`"));
            output.problems.push(match &section.package {
                Some(package) => format!("{package}: {text}"),
                None => text,
            });
        }
        if let Some(package) = section.package {
            let spreads = !section.is_told_by_vet && from_vet.is_none();
            let broken = output
                .broken
                .entry(package)
                .or_insert(Broken { why, spreads });
            broken.spreads |= spreads;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{Missing, Output, is_outside_workspace, read, too_old_go};

    fn errors(output: &Output) -> Vec<(String, &str)> {
        output
            .errors
            .iter()
            .map(|error| {
                let place = format!("{}:{}:{}", error.file, error.line, error.column);
                (place, error.message.as_str())
            })
            .collect()
    }

    fn at<'a>(expected: &[(&str, &'a str)]) -> Vec<(String, &'a str)> {
        expected
            .iter()
            .map(|(place, message)| ((*place).to_owned(), *message))
            .collect()
    }

    #[test]
    fn a_missing_header_does_not_swallow_the_error_before_it() {
        let output = read(
            "",
            "# example.com/svc\nvet: ./main.go:3:15: undefined: gone\n\thave (int | string)\nIn file included from ./a.h:1,\n                 from ./main.go:3:\n./main.go:3:11: fatal error: nope.h: No such file or directory\n    3 | // #include <nope.h>\n      |           ^~~~~~~~\ncompilation terminated.\n1 error generated.\n",
        );
        assert_eq!(
            errors(&output),
            at(&[("./main.go:3:15", "undefined: gone; have (int | string)")])
        );
        assert_eq!(
            output.missing[&Missing::CLibrary],
            "./main.go:3:11: fatal error: nope.h: No such file or directory"
        );
        assert_eq!(output.problems, [""; 0]);
    }

    #[test]
    fn a_warning_of_the_c_compiler_far_down_in_a_file_is_no_problem() {
        for line in ["     7", "125566"] {
            let output = read(
                "",
                &format!(
                    "# example.com/db\ndb.c: In function 'find':\ndb.c:{}:10: warning: assignment discards 'const' qualifier\n{line} |   tail = strrchr(name, '_');\n       |        ^\n",
                    line.trim()
                ),
            );
            assert_eq!(output.problems, [""; 0], "{line}");
            assert_eq!(errors(&output), []);
            assert!(output.broken.is_empty(), "{line}");
        }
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
            at(&[
                ("b/b.go:3:23", "undefined: undefinedx"),
                (
                    "c/c.go:6:11",
                    "cannot use T{} as I value: wrong type for method M); have M(); want M(int)"
                ),
            ])
        );
        assert_eq!(output.problems, [""; 0]);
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
        assert_eq!(
            errors(&output),
            at(&[("d/d.go:3:9", "undefined: undefinedy")])
        );
    }

    #[test]
    fn an_import_that_no_download_brings_is_an_error_at_its_place() {
        let output = read(
            "",
            "a.go:3:8: no required module provides package github.com/nope/x; to add it:\n\tgo get github.com/nope/x\n",
        );
        assert_eq!(
            errors(&output),
            at(&[(
                "a.go:3:8",
                "no required module provides package github.com/nope/x; run `go get github.com/nope/x`"
            )])
        );
        assert!(output.missing.is_empty());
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
            output.missing[&Missing::Module],
            "a.go:3:8: github.com/a/x@v1.0.0: module lookup disabled by GOPROXY=off"
        );
        assert_eq!(errors(&output), []);
        let toolchain = "go: go.mod requires go >= 1.99 (running go 1.22.0; GOTOOLCHAIN=local)\n";
        assert_eq!(too_old_go(toolchain), Some("1.22.0"));
        assert!(
            read("", toolchain)
                .missing
                .contains_key(&Missing::Toolchain)
        );
    }

    #[test]
    fn a_module_go_cannot_enter_says_which_kind_it_is() {
        let empty = "go: warning: \"./...\" matched no packages\nno packages to vet\n";
        assert!(read("", empty).no_packages);
        let fence = "go: error reading go.mod: missing module declaration. To specify the module path:\n\tgo mod edit -module=example.com/mod\n";
        assert!(read("", fence).no_module);
        let outside = "pattern ./...: directory prefix . does not contain modules listed in go.work or their selected dependencies\n";
        assert!(is_outside_workspace(outside));
        let cycle =
            "package a\n\timports b from a.go\n\timports a from b.go: import cycle not allowed\n";
        assert_eq!(
            read("", cycle).problems,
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
            output.problems,
            ["go: errors parsing go.mod: go.mod:4: unknown directive: garbage"]
        );
    }

    #[test]
    fn a_go_mod_with_parts_that_only_a_newer_go_knows_needs_that_go() {
        let version = "go: errors parsing go.mod:\n/m/go.mod:3: invalid go version '1.22.0': must match format 1.23\n/m/go.mod:5: unknown directive: toolchain\n";
        let block = "go: errors parsing go.mod:\ngo.mod:5: unknown block type: ignore\n";
        for text in [version, block] {
            let output = read("", text);
            assert!(output.missing.contains_key(&Missing::Toolchain), "{text}");
            assert_eq!(output.problems, [""; 0]);
        }
        for text in [
            "go: errors parsing go.mod:\ngo.mod:3: invalid go version '1.22x': must match format 1.23\n",
            "go: errors parsing go.mod:\ngo.mod:3: invalid go version '1.22.0.1': must match format 1.23.0\n",
        ] {
            let output = read("", text);
            assert!(output.missing.is_empty(), "{text}");
            assert_eq!(output.problems.len(), 1, "{text}");
        }
    }

    #[test]
    fn an_old_vendor_folder_says_how_to_renew_it() {
        let output = read(
            "",
            "go: inconsistent vendoring in /m:\n\texample.com/dep@v1.0.1: is explicitly required in go.mod, but not marked as explicit in vendor/modules.txt\n\n\tTo ignore the vendor directory, use -mod=readonly or -mod=mod.\n\tTo sync the vendor directory, run:\n\t\tgo mod vendor\n",
        );
        assert_eq!(
            output.problems,
            [
                "go: inconsistent vendoring in /m: example.com/dep@v1.0.1: is explicitly required in go.mod, but not marked as explicit in vendor/modules.txt; run `go mod vendor`"
            ]
        );
    }

    #[test]
    fn files_that_are_not_built_yet_are_no_mistake_in_the_code() {
        let line = "a.go:5:12: pattern dist/x.txt: no matching files found";
        assert_eq!(read("", line).missing[&Missing::Embedded], line);
    }

    #[test]
    fn windows_paths_keep_their_drive_and_separators() {
        let output = read(
            "",
            "vet: .\\s.go:3:9: expected ')', found '{'\r\nC:\\work\\a b\\d.go:7:2: undefined: x\r\n",
        );
        assert_eq!(
            errors(&output),
            at(&[
                (".\\s.go:3:9", "expected ')', found '{'"),
                ("C:\\work\\a b\\d.go:7:2", "undefined: x"),
            ])
        );
    }

    #[test]
    fn vet_names_itself_with_its_extension_on_windows() {
        let said = |name: &str| {
            let lines =
                format!("# example.com/m/b\n{name}: b\\b.go:3:23: undefined: undefined1\r\n");
            read("", &lines)
        };
        for name in ["vet", "vet.exe"] {
            let output = said(name);
            assert_eq!(
                errors(&output),
                at(&[("b\\b.go:3:23", "undefined: undefined1")])
            );
            assert!(output.broken.values().all(|broken| !broken.spreads));
        }
    }

    #[test]
    fn what_a_c_compiler_says_is_no_error_of_go_unless_it_stops_the_build() {
        let warnings = "# example.com/w/dep\ndep.go:5:2: warning: #warning old header [-Wcpp]\n    5 | #warning old header\n      |  ^~~~~~~\nx.c: In function 'f':\nx.c:3:2: warning: unused variable 'a' [-Wunused-variable]\n";
        let output = read("{}", warnings);
        assert_eq!(output.errors, []);
        assert_eq!(output.problems, [""; 0]);
        assert!(output.broken.is_empty());

        let error = "# example.com/c\n./a.go: In function 'f':\n./a.go:3:30: error: 'nope' undeclared (first use in this function)\n    3 | // static int f(void) { return nope; }\n      |                              ^~~~\n./a.go:3:30: note: each undeclared identifier is reported only once\n";
        assert_eq!(
            errors(&read("", error)),
            at(&[(
                "./a.go:3:30",
                "'nope' undeclared (first use in this function)"
            )])
        );

        let header = "# example.com/c\n./a.go:3:10: fatal error: notthere.h: No such file or directory\n    3 | #include <notthere.h>\n      |          ^~~~~~~~~~~~\ncompilation terminated.\n";
        let library = "# example.com/c\n# [pkg-config --cflags  -- notthere]\nPackage notthere was not found in the pkg-config search path.\nPerhaps you should add the directory containing `notthere.pc'\nto the PKG_CONFIG_PATH environment variable\n";
        for text in [header, library] {
            let output = read("", text);
            assert!(output.missing.contains_key(&Missing::CLibrary), "{text}");
            assert_eq!(output.errors, []);
            assert_eq!(output.problems, [""; 0]);
            assert!(output.broken["example.com/c"].spreads);
        }
    }

    #[test]
    fn a_line_directive_can_leave_out_the_column() {
        let output = read(
            "",
            "# example.com/y\n# [example.com/y]\nvet: ./expr.y:14: undefined: undef\n",
        );
        assert_eq!(
            errors(&output),
            at(&[("./expr.y:14:1", "undefined: undef")])
        );
        assert!(!output.broken["example.com/y"].spreads);
    }

    #[test]
    fn each_load_error_is_told_on_its_own() {
        let output = read(
            "",
            "a/a.go:5:12: pattern dist/x.txt: no matching files found\nfound packages x (x.go) and y (y.go) in /work/m\npackage example.com/cmd\n\timports example.com/win: build constraints exclude all Go files in /work/win\n",
        );
        assert_eq!(
            output.missing.keys().collect::<Vec<_>>(),
            [&Missing::Embedded, &Missing::System]
        );
        assert_eq!(
            output.problems,
            ["found packages x (x.go) and y (y.go) in /work/m"]
        );
        assert!(!output.reached_packages);
    }
}
