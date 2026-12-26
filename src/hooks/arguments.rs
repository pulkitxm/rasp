#[derive(Debug, Clone, Copy)]
struct Options {
    quiet: &'static [&'static str],
    quiet_valued: &'static [&'static str],
    told: &'static [&'static str],
    told_valued: &'static [&'static str],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Arguments<'a> {
    pub(super) paths: Vec<&'a str>,
    pub(super) dropped: Vec<String>,
}

#[expect(clippy::too_many_lines, reason = "one table with a row for each tool")]
fn options(tool: &str) -> Option<Options> {
    Some(match tool {
        "actionlint" => Options {
            quiet: &["-color", "-no-color"],
            quiet_valued: &[],
            told: &["-verbose"],
            told_valued: &["-config-file", "-ignore", "-shellcheck", "-pyflakes"],
        },
        "biome" => Options {
            quiet: &[
                "--write",
                "--fix",
                "--apply",
                "--staged",
                "--no-errors-on-unmatched",
            ],
            quiet_valued: &["--colors", "--files-ignore-unknown"],
            told: &[
                "--unsafe",
                "--apply-unsafe",
                "--error-on-warnings",
                "--skip-errors",
                "--verbose",
            ],
            told_valued: &[
                "--config-path",
                "--max-diagnostics",
                "--diagnostic-level",
                "--only",
                "--skip",
            ],
        },
        "black" => Options {
            quiet: &[
                "--check",
                "-q",
                "--quiet",
                "--fast",
                "--safe",
                "--color",
                "--no-color",
            ],
            quiet_valued: &[],
            told: &[
                "--preview",
                "--unstable",
                "-S",
                "--skip-string-normalization",
                "-C",
                "--skip-magic-trailing-comma",
                "--pyi",
            ],
            told_valued: &[
                "-l",
                "--line-length",
                "-t",
                "--target-version",
                "--config",
                "--exclude",
                "--extend-exclude",
                "--force-exclude",
                "--include",
                "-W",
                "--workers",
            ],
        },
        "codespell" => Options {
            quiet: &["-w", "--write-changes"],
            quiet_valued: &["-q", "--quiet-level"],
            told: &["-f", "--check-filenames", "-H", "--check-hidden"],
            told_valued: &[
                "-L",
                "--ignore-words-list",
                "-I",
                "--ignore-words",
                "-S",
                "--skip",
                "-x",
                "--exclude-file",
                "--builtin",
            ],
        },
        "cspell" => Options {
            quiet: &[
                "--no-progress",
                "--no-summary",
                "--quiet",
                "--no-must-find-files",
                "--color",
                "--no-color",
            ],
            quiet_valued: &[],
            told: &["--gitignore", "--show-suggestions", "--cache", "--dot"],
            told_valued: &[
                "-c",
                "--config",
                "-e",
                "--exclude",
                "--locale",
                "--language-id",
            ],
        },
        "eslint" => Options {
            quiet: &[
                "--fix",
                "--cache",
                "--color",
                "--no-color",
                "--no-error-on-unmatched-pattern",
                "--no-warn-ignored",
                "--quiet",
            ],
            quiet_valued: &["--cache-file", "--cache-location", "--cache-strategy"],
            told: &[
                "--no-eslintrc",
                "--report-unused-disable-directives",
                "--no-ignore",
                "--no-inline-config",
            ],
            told_valued: &[
                "--max-warnings",
                "--ext",
                "-c",
                "--config",
                "-f",
                "--format",
                "--rule",
                "--ignore-path",
                "--ignore-pattern",
                "--rulesdir",
                "--resolve-plugins-relative-to",
                "--parser",
                "--parser-options",
                "--plugin",
                "--env",
                "--global",
                "--fix-type",
                "--flag",
            ],
        },
        "flake8" => Options {
            quiet: &["--count", "--statistics", "--show-source", "-q", "--quiet"],
            quiet_valued: &["--color"],
            told: &[],
            told_valued: &[
                "--max-line-length",
                "--ignore",
                "--extend-ignore",
                "--select",
                "--extend-select",
                "--exclude",
                "--extend-exclude",
                "--config",
                "--max-complexity",
                "--per-file-ignores",
                "--format",
                "-j",
                "--jobs",
            ],
        },
        "hadolint" => Options {
            quiet: &["--no-color"],
            quiet_valued: &[],
            told: &[],
            told_valued: &[
                "-c",
                "--config",
                "-f",
                "--format",
                "-t",
                "--failure-threshold",
                "--ignore",
                "--trusted-registry",
                "--error",
                "--warning",
                "--info",
                "--style",
            ],
        },
        "isort" => Options {
            quiet: &[
                "--check-only",
                "--check",
                "-c",
                "--diff",
                "-q",
                "--quiet",
                "--filter-files",
                "--atomic",
                "--color",
            ],
            quiet_valued: &[],
            told: &[
                "--trailing-comma",
                "--tc",
                "--float-to-top",
                "--force-sort-within-sections",
                "--combine-as",
                "--use-parentheses",
                "--up",
                "--gitignore",
            ],
            told_valued: &[
                "--profile",
                "-l",
                "--line-length",
                "--line-width",
                "-w",
                "-j",
                "--jobs",
                "-m",
                "--multi-line",
                "-p",
                "--project",
                "-o",
                "--thirdparty",
                "--known-first-party",
                "--settings-path",
                "--settings-file",
                "--settings",
                "--sp",
                "--src",
                "--skip",
                "-s",
                "--skip-glob",
            ],
        },
        "oxlint" => Options {
            quiet: &["--fix", "--quiet"],
            quiet_valued: &[],
            told: &["--deny-warnings", "--type-aware", "--no-ignore"],
            told_valued: &[
                "-c",
                "--config",
                "-A",
                "--allow",
                "-W",
                "--warn",
                "-D",
                "--deny",
                "-f",
                "--format",
                "--max-warnings",
                "--ignore-pattern",
                "--ignore-path",
                "--tsconfig",
                "--threads",
            ],
        },
        "prettier" => Options {
            quiet: &[
                "--write",
                "-w",
                "--check",
                "-c",
                "--list-different",
                "-l",
                "--ignore-unknown",
                "-u",
                "--cache",
                "--color",
                "--no-color",
                "--no-error-on-unmatched-pattern",
            ],
            quiet_valued: &[
                "--log-level",
                "--loglevel",
                "--cache-location",
                "--cache-strategy",
            ],
            told: &[
                "--single-quote",
                "--no-semi",
                "--use-tabs",
                "--no-config",
                "--no-editorconfig",
                "--jsx-single-quote",
                "--no-bracket-spacing",
            ],
            told_valued: &[
                "--config",
                "--config-precedence",
                "--ignore-path",
                "--plugin",
                "--parser",
                "--tab-width",
                "--print-width",
                "--trailing-comma",
                "--end-of-line",
                "--prose-wrap",
                "--arrow-parens",
                "--quote-props",
            ],
        },
        "pylint" => Options {
            quiet: &["--color"],
            quiet_valued: &[],
            told: &["-rn", "-sn"],
            told_valued: &[
                "-d",
                "--disable",
                "-e",
                "--enable",
                "--rcfile",
                "--fail-under",
                "--fail-on",
                "-j",
                "--jobs",
                "--output-format",
                "-f",
                "--max-line-length",
                "--reports",
                "--score",
                "--ignore",
                "--load-plugins",
            ],
        },
        "ruff" => Options {
            quiet: &[
                "--fix",
                "--check",
                "--diff",
                "--exit-non-zero-on-fix",
                "--force-exclude",
                "--quiet",
                "-q",
                "--no-cache",
            ],
            quiet_valued: &["--color", "--cache-dir"],
            told: &[
                "--unsafe-fixes",
                "--show-fixes",
                "--preview",
                "--no-preview",
            ],
            told_valued: &[
                "--config",
                "--select",
                "--ignore",
                "--extend-select",
                "--extend-ignore",
                "--line-length",
                "--target-version",
                "--output-format",
                "--fixable",
                "--unfixable",
                "--extend-fixable",
                "--per-file-ignores",
                "--exclude",
                "--extend-exclude",
            ],
        },
        "shellcheck" => Options {
            quiet: &["--color", "-C"],
            quiet_valued: &[],
            told: &["-x", "--external-sources", "-a", "--check-sourced"],
            told_valued: &[
                "-S",
                "--severity",
                "-e",
                "--exclude",
                "-f",
                "--format",
                "-s",
                "--shell",
                "-o",
                "--enable",
                "-i",
                "--include",
                "-P",
                "--source-path",
            ],
        },
        "typos" => Options {
            quiet: &["-w", "--write-changes", "--force-exclude", "-q", "--quiet"],
            quiet_valued: &["--color"],
            told: &["--hidden", "--sort"],
            told_valued: &[
                "-c",
                "--config",
                "--exclude",
                "--format",
                "--locale",
                "--type",
            ],
        },
        _ => return None,
    })
}

pub(super) fn split<'a>(tool: &str, args: &[&'a str]) -> Option<Arguments<'a>> {
    let options = options(tool)?;
    let mut found = Arguments::default();
    let mut rest = args.iter().copied();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            found.paths.extend(rest);
            break;
        }
        if matches!(arg, "true" | "false") {
            return None;
        }
        if !arg.starts_with('-') || arg == "-" {
            found.paths.push(arg);
            continue;
        }
        let name = arg.split('=').next().unwrap_or(arg);
        let is_quiet = options.quiet.contains(&name) || options.quiet_valued.contains(&name);
        let takes_value =
            options.quiet_valued.contains(&name) || options.told_valued.contains(&name);
        if !is_quiet && !takes_value && !options.told.contains(&name) {
            return None;
        }
        let shown = if takes_value && name == arg {
            format!("{arg} {}", rest.next()?)
        } else {
            arg.to_owned()
        };
        if !is_quiet {
            found.dropped.push(shown);
        }
    }
    Some(found)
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
                    "--color",
                    "-c",
                    "a.json",
                    "--ext=.js",
                    "src"
                ]
            ),
            Some(Arguments {
                paths: vec!["src"],
                dropped: vec![
                    "--max-warnings 0".to_owned(),
                    "-c a.json".to_owned(),
                    "--ext=.js".to_owned()
                ],
            }),
            "eslint"
        );
        let paths = |tool: &str, args: &[&'static str]| split(tool, args).map(|found| found.paths);
        assert_eq!(
            paths("prettier", &["-c", "src", "--log-level", "warn", "lib"]),
            Some(vec!["src", "lib"]),
            "prettier"
        );
        assert_eq!(
            paths("black", &["-l", "100", "a.py"]),
            Some(vec!["a.py"]),
            "black"
        );
        assert_eq!(
            paths("ruff", &["check", "--color", "never", "src"]),
            Some(vec!["check", "src"]),
            "ruff"
        );
        assert_eq!(
            paths("eslint", &["--unknown", "src"]),
            None,
            "an unknown option"
        );
        assert_eq!(paths("make", &["src"]), None, "an unknown tool");
    }

    #[test]
    fn shell_syntax_is_not_plain() {
        for line in ["a | b", "a ; b", "a > b", "a 'b c'", "a $(b)", "a || b"] {
            assert!(!is_plain(&line.split(' ').collect::<Vec<_>>()), "{line}");
        }
        assert!(is_plain(&["eslint", "\"src/**/*.ts\"", "{files}"]), "plain");
    }
}
