use std::path::Path;

use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RubySettings {
    #[serde(default)]
    pub(crate) allow_unfollowed_settings: bool,
}

const ONLY_CHANGE_WHAT_IS_SHOWN: &[&str] = &[
    "--cache",
    "--cache-root",
    "--color",
    "--debug",
    "--display-cop-names",
    "--display-only-correctable",
    "--display-only-fail-level-offenses",
    "--display-only-failed",
    "--display-only-safe-correctable",
    "--display-style-guide",
    "--display-time",
    "--extra-details",
    "--fail-fast",
    "--fail-level",
    "--force-exclusion",
    "--format",
    "--no-color",
    "--no-display-cop-names",
    "--no-parallel",
    "--no-server",
    "--out",
    "--parallel",
    "--server",
    "--stderr",
    "-D",
    "-E",
    "-F",
    "-P",
    "-S",
    "-d",
];

const SHOWN_WITH_A_VALUE: &[&str] = &["-f", "-o"];

const WRITES: &[&str] = &[
    "-A",
    "-a",
    "-x",
    "--auto-correct",
    "--auto-correct-all",
    "--auto-gen-config",
    "--autocorrect",
    "--autocorrect-all",
    "--disable-uncorrectable",
    "--fix-layout",
    "--regenerate-todo",
    "--safe-auto-correct",
    "--safe-autocorrect",
];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct CommandLine {
    pub(super) in_file: Vec<String>,
    pub(super) in_variable: Vec<String>,
    pub(super) writes: Vec<String>,
}

impl CommandLine {
    pub(super) fn read(dir: &Path) -> Self {
        let file = std::fs::read_to_string(dir.join(".rubocop")).unwrap_or_default();
        let variable = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
        Self::parse(&file, &variable)
    }

    fn parse(file: &str, variable: &str) -> Self {
        let mut line = Self::default();
        for (is_file, text) in [(true, file), (false, variable)] {
            for word in text.split_whitespace() {
                let word = word.trim_matches(['"', '\'']);
                if !word.starts_with('-') {
                    continue;
                }
                let name = word.split('=').next().unwrap_or(word);
                if WRITES.contains(&name) {
                    line.writes.push(name.to_owned());
                } else if !changes_only_what_is_shown(name) {
                    let found = if is_file {
                        &mut line.in_file
                    } else {
                        &mut line.in_variable
                    };
                    if !found.iter().any(|known| known == name) {
                        found.push(name.to_owned());
                    }
                }
            }
        }
        line
    }

    pub(super) fn changes_results(&self) -> bool {
        !self.in_file.is_empty() || !self.in_variable.is_empty()
    }

    pub(super) fn gaps(&self) -> Vec<String> {
        [
            (".rubocop", &self.in_file),
            ("RUBOCOP_OPTS", &self.in_variable),
        ]
        .into_iter()
        .filter(|(_, options)| !options.is_empty())
        .map(|(origin, options)| format!("{} in {origin}", options.join(" and ")))
        .collect()
    }
}

fn changes_only_what_is_shown(name: &str) -> bool {
    ONLY_CHANGE_WHAT_IS_SHOWN.contains(&name)
        || SHOWN_WITH_A_VALUE
            .iter()
            .any(|short| name.starts_with(short))
}

#[cfg(test)]
mod tests {
    use super::CommandLine;

    #[test]
    fn only_options_that_change_what_is_shown_are_ignored() {
        let shown = CommandLine::parse(
            "--format progress -fjson --display-cop-names -D -S -E --color --fail-level=W\n",
            "--parallel --out report.txt -oreport --no-server",
        );
        assert_eq!(shown, CommandLine::default());
        let changing = CommandLine::parse(
            "--config cfg/style.yml\n--require ./x.rb --only Style -c other --enable-pending-cops",
            "--except=Layout --plugin rubocop-rspec -l",
        );
        assert_eq!(
            changing.in_file,
            [
                "--config",
                "--require",
                "--only",
                "-c",
                "--enable-pending-cops"
            ]
        );
        assert_eq!(changing.in_variable, ["--except", "--plugin", "-l"]);
        assert_eq!(
            changing.gaps(),
            [
                "--config and --require and --only and -c and --enable-pending-cops in .rubocop",
                "--except and --plugin and -l in RUBOCOP_OPTS"
            ]
        );
        let writing = CommandLine::parse("-A", "--autocorrect");
        assert_eq!(writing.writes, ["-A", "--autocorrect"]);
        assert!(!writing.changes_results());
    }
}
