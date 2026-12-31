use crate::Source;
use crate::dialect::Dialect;
use crate::found::Found;

pub(super) fn check(source: &Source<'_>, found: &mut Found) {
    let text = source.text;
    let first = text.lines().next().unwrap_or_default();
    misspelled(first, found);
    let line = source.shebang.line;
    let start = source.shebang.start;
    if !line.is_empty() {
        misplaced(text, start, found);
    }
    let inside = line.strip_prefix("#!").unwrap_or_default();
    let span = (start, start + line.len());
    if inside.trim().is_empty() {
        if !source.stated && !source.is_broken() && Dialect::of_file(source.name).is_none() {
            found.add(
                2148,
                span,
                "nothing says which shell runs this script, add a first line such as #!/bin/sh",
            );
        }
        return;
    }
    let path = inside.trim_start();
    if !path.starts_with('/') && !source.stated {
        found.add(
            2239,
            span,
            "the first line needs the full path of the interpreter",
        );
    }
    if path.trim_end().ends_with('/') {
        found.add(
            2246,
            span,
            "the first line names a folder and not an interpreter",
        );
        return;
    }
    let mut words = path.split_ascii_whitespace();
    let is_env = words
        .next()
        .is_some_and(|program| program.ends_with("/env"));
    let second = words.next();
    let splits = is_env
        && second.is_some_and(|word| word.starts_with("-S") || word.starts_with("--split-string"));
    if words.next().is_some() && !splits {
        found.add(
            2096,
            span,
            "most systems hand over everything after the interpreter as one argument",
        );
    }
    if source.stated {
        return;
    }
    if source.shebang.is_unsupported() {
        found.add(
            1071,
            (0, 0),
            "only scripts for sh, bash, dash, ksh and busybox can be checked",
        );
    } else if source.shebang.dialect.is_none() {
        found.add(
            1008,
            (0, 0),
            "this interpreter is not known, name the shell with a comment such as # shellcheck shell=sh",
        );
    } else if matches!(source.shebang.program, "ash") && !is_busybox(path) {
        found.add(
            2187,
            span,
            "ash is checked as dash, # shellcheck shell=dash says so and hides this",
        );
    }
}

fn is_busybox(path: &str) -> bool {
    path.split_ascii_whitespace()
        .next()
        .is_some_and(|program| program.ends_with("busybox"))
}

fn misspelled(first: &str, found: &mut Found) {
    if let Some(rest) = first.strip_prefix('#') {
        let path = rest.trim_start_matches([' ', '\t']);
        let names_shell = || {
            path.split_ascii_whitespace()
                .next()
                .is_some_and(|program| program.ends_with("sh") || program.ends_with("/env"))
        };
        if path.starts_with('/') && (path.len() == rest.len() || names_shell()) {
            found.add(
                1113,
                (1, 1),
                "the first line has to start with #! and not with #",
            );
        }
        let after = path.strip_prefix('!').map(str::trim_start);
        if path.len() < rest.len() && after.is_some_and(|path| path.starts_with('/')) {
            found.add(1115, (1, 1), "there must be no space between # and !");
        }
    } else if first.starts_with("!#") {
        found.add(
            1084,
            (0, 2),
            "the first line has to start with #! and not with !#",
        );
    } else if first.starts_with("!/") {
        found.add(
            1104,
            (0, 0),
            "the first line has to start with #! and not with !",
        );
    }
}

fn misplaced(text: &str, start: usize, found: &mut Found) {
    let line = text
        .get(..start)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |at| at + 1);
    if line > 0 {
        found.add(
            1128,
            (line, line),
            "only the first line can name the interpreter, move this up",
        );
    }
    if line < start {
        found.add(1114, (line, line), "there must be nothing in front of #!");
    }
}

#[cfg(test)]
mod tests {
    use crate::{NoFiles, Settings, check};

    fn codes(name: &str, text: &str) -> Vec<(u16, usize, usize)> {
        let report = check(name, text, &Settings::default(), &NoFiles).unwrap();
        report
            .findings
            .iter()
            .map(|finding| (finding.code, finding.start, finding.end))
            .collect()
    }

    #[test]
    fn a_script_names_its_shell() {
        for text in ["a", "# a\na", ""] {
            assert_eq!(codes("a.sh", text), [(2148, 0, 0)], "{text}");
        }
        assert_eq!(codes("a", "#!\na"), [(2148, 0, 2)]);
        assert_eq!(codes("a.bash", "a"), []);
        for text in [
            "#!/bin/sh\na",
            "# shellcheck shell=sh\na",
            "# shellcheck disable=SC2148\na",
            "#shellcheck shell=sh\n\n# b\n",
        ] {
            assert_eq!(codes("a.sh", text), [], "{text}");
        }
    }

    #[test]
    fn an_unknown_interpreter_is_reported() {
        assert_eq!(codes("a", "#!/usr/bin/env nix-shell\na"), [(1008, 0, 0)]);
        assert_eq!(codes("a", "#!/usr/bin/env\na"), [(1008, 0, 0)]);
        assert_eq!(codes("a", "#!/bin/zsh -f\na"), [(1071, 0, 0)]);
        assert_eq!(codes("a", "#!/bin/ash\na"), [(2187, 0, 10)]);
        assert_eq!(codes("a", "#!/bin/zsh\n# shellcheck shell=sh\na"), []);
    }

    #[test]
    fn a_wrong_first_line_is_reported() {
        assert_eq!(codes("a.bash", "#/bin/sh\na"), [(1113, 1, 1)]);
        assert_eq!(codes("a.bash", "# /etc/passwd holds users\na"), []);
        assert_eq!(codes("a.bash", "# !/bin/sh\na"), [(1115, 1, 1)]);
        assert_eq!(codes("a", " #!/bin/sh\na"), [(1114, 0, 0)]);
        assert_eq!(codes("a", "# b\n\n#!/bin/sh\na"), [(1128, 5, 5)]);
        assert_eq!(codes("a", "#!bash\na"), [(2239, 0, 6)]);
        assert_eq!(codes("a", "#!/bin/\na"), [(2246, 0, 7)]);
        assert_eq!(codes("a", "#!/usr/bin/env bash -e\na"), [(2096, 0, 22)]);
        assert_eq!(codes("a", "#!/usr/bin/env -S bash -e\na"), []);
    }
}
