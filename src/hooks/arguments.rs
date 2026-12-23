const VALUED: &[&str] = &[
    "--arrow-parens",
    "--cache-dir",
    "--cache-file",
    "--cache-location",
    "--cache-strategy",
    "--color",
    "--config",
    "--config-path",
    "--config-precedence",
    "--cwd",
    "--diagnostic-level",
    "--disable",
    "--enable",
    "--end-of-line",
    "--exclude",
    "--exclude-dir",
    "--exec",
    "--ext",
    "--extend-ignore",
    "--extend-select",
    "--extension",
    "--extra-ignore",
    "--fail-under",
    "--fix-type",
    "--format",
    "--ignore",
    "--ignore-path",
    "--ignore-pattern",
    "--ignore-words",
    "--ignore-words-list",
    "--known-first-party",
    "--line-length",
    "--log-level",
    "--loglevel",
    "--max-complexity",
    "--max-diagnostics",
    "--max-line-length",
    "--max-warnings",
    "--multi-line",
    "--output-file",
    "--output-format",
    "--parser",
    "--parser-options",
    "--per-file-ignores",
    "--plugin",
    "--print-width",
    "--profile",
    "--prose-wrap",
    "--rcfile",
    "--resolve-plugins-relative-to",
    "--rule",
    "--rulesdir",
    "--select",
    "--severity",
    "--settings-path",
    "--shell",
    "--skip",
    "--src",
    "--stdin-filename",
    "--tab-width",
    "--target-version",
    "--trailing-comma",
    "--tsconfig",
    "--workers",
];
const HARMLESS: &[&str] = &[
    "--",
    "--apply",
    "--apply-unsafe",
    "--cache",
    "--cache-dir",
    "--cache-file",
    "--cache-location",
    "--cache-strategy",
    "--check",
    "--check-only",
    "--color",
    "--colors",
    "--diff",
    "--exit-non-zero-on-fix",
    "--files-ignore-unknown",
    "--fix",
    "--force-exclude",
    "--ignore-unknown",
    "--list-different",
    "--log-level",
    "--loglevel",
    "--no-color",
    "--no-error-on-unmatched-pattern",
    "--no-errors-on-unmatched",
    "--no-warn-ignored",
    "--quiet",
    "--staged",
    "--write",
    "-c",
    "-l",
    "-q",
    "-u",
    "-w",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Arguments<'a> {
    pub(super) paths: Vec<&'a str>,
    pub(super) dropped: Vec<String>,
}

pub(super) fn split<'a>(tool: &str, args: &[&'a str]) -> Arguments<'a> {
    let mut found = Arguments::default();
    let mut rest = args.iter().copied();
    while let Some(arg) = rest.next() {
        if !arg.starts_with('-') || arg == "-" {
            found.paths.push(arg);
            continue;
        }
        let (name, inline) = arg
            .split_once('=')
            .map_or((arg, None), |(name, value)| (name, Some(value)));
        let value = if inline.is_none() && takes_value(tool, name) {
            rest.next()
        } else {
            None
        };
        if HARMLESS.contains(&name) && !takes_value_as_short(tool, name) {
            continue;
        }
        found
            .dropped
            .push(value.map_or_else(|| arg.to_owned(), |value| format!("{arg} {value}")));
    }
    found
}

fn takes_value(tool: &str, name: &str) -> bool {
    VALUED.contains(&name) || takes_value_as_short(tool, name)
}

fn takes_value_as_short(tool: &str, name: &str) -> bool {
    match tool {
        "black" => matches!(name, "-l" | "-t" | "-W"),
        "codespell" => matches!(name, "-I" | "-L" | "-S" | "-x"),
        "cspell" | "typos" => name == "-c",
        "eslint" => matches!(name, "-c" | "-f" | "-o"),
        "hadolint" => matches!(name, "-c" | "-f" | "-t"),
        "isort" => matches!(name, "-j" | "-l" | "-m" | "-p" | "-s"),
        "oxlint" => matches!(name, "-A" | "-D" | "-W" | "-c" | "-f"),
        "pylint" => matches!(name, "-d" | "-e" | "-f" | "-j"),
        "shellcheck" => matches!(name, "-S" | "-e" | "-f" | "-o" | "-s"),
        _ => false,
    }
}

pub(super) fn is_plain(tokens: &[&str]) -> bool {
    tokens.iter().all(|token| {
        !token.contains(['|', ';', '<', '>', '&', '`', '\\'])
            && !token.contains("$(")
            && token.matches('"').count() % 2 == 0
            && token.matches('\'').count() % 2 == 0
    })
}

#[cfg(test)]
mod tests {
    use super::{Arguments, is_plain, split};

    #[test]
    fn values_of_options_are_not_paths() {
        assert_eq!(
            split(
                "eslint",
                &[
                    "--max-warnings",
                    "0",
                    "--cache",
                    "-c",
                    "a.json",
                    "--ext=.js",
                    "src"
                ]
            ),
            Arguments {
                paths: vec!["src"],
                dropped: vec![
                    "--max-warnings 0".to_owned(),
                    "-c a.json".to_owned(),
                    "--ext=.js".to_owned()
                ],
            },
            "eslint"
        );
        assert_eq!(
            split("prettier", &["-c", "src", "--log-level", "warn", "lib"]).paths,
            ["src", "lib"],
            "prettier"
        );
        assert_eq!(split("black", &["-l", "100", "a.py"]).paths, ["a.py"]);
    }

    #[test]
    fn shell_syntax_is_not_plain() {
        for line in ["a | b", "a ; b", "a > b", "a 'b c'", "a $(b)", "a || b"] {
            assert!(!is_plain(&line.split(' ').collect::<Vec<_>>()), "{line}");
        }
        assert!(is_plain(&["eslint", "\"src/**/*.ts\"", "{files}"]), "plain");
    }
}
