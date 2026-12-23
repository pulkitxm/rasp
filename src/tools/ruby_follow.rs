use std::collections::HashSet;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RubySettings {
    #[serde(default)]
    pub(crate) allow_unfollowed_settings: bool,
}

const SHOWS: &[&str] = &[
    "--cache",
    "--cache-root",
    "--color",
    "--debug",
    "--display-cop-names",
    "--display-style-guide",
    "--display-time",
    "--extra-details",
    "--fail-level",
    "--force-exclusion",
    "--format",
    "--memory",
    "--no-color",
    "--no-display-cop-names",
    "--no-parallel",
    "--no-server",
    "--out",
    "--parallel",
    "--profile",
    "--server",
    "--stderr",
];

const HIDES: &[&str] = &[
    "--changed",
    "--disable-all-cops",
    "--display-only-correctable",
    "--display-only-fail-level-offenses",
    "--display-only-failed",
    "--display-only-safe-correctable",
    "--display-suppressed",
    "--fail-fast",
    "--list-target-files",
    "--max-offenses-per-cop",
    "--only-recognized-file-types",
];

const WRITES: &[&str] = &[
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

const SELECTS: &[&str] = &["--lint", "--only"];

const CHANGES: &[&str] = &["--config", "--except", "--plugin", "--require", "--safe"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Shows,
    Hides,
    Writes,
    Selects,
    Changes,
}

const LISTED: &[(Effect, &[&str])] = &[
    (Effect::Writes, WRITES),
    (Effect::Hides, HIDES),
    (Effect::Shows, SHOWS),
    (Effect::Selects, SELECTS),
    (Effect::Changes, CHANGES),
];

fn long_effect(name: &str) -> Effect {
    let listed = |matches: fn(&str, &str) -> bool| {
        LISTED
            .iter()
            .find(|(_, names)| names.iter().any(|known| matches(known, name)))
            .map(|(effect, _)| *effect)
    };
    listed(|known, name| known == name)
        .or_else(|| listed(|known, name| known.starts_with(name)))
        .unwrap_or(Effect::Changes)
}

fn options_in(word: &str) -> Vec<(Effect, String)> {
    if word.starts_with("--") {
        let name = word.split('=').next().unwrap_or(word);
        return vec![(long_effect(name), name.to_owned())];
    }
    let mut options = Vec::new();
    for flag in word.chars().skip(1) {
        let (effect, takes_the_rest) = match flag {
            'a' | 'A' | 'x' => (Effect::Writes, false),
            'F' | 'L' => (Effect::Hides, false),
            'l' => (Effect::Selects, false),
            'D' | 'E' | 'P' | 'S' | 'd' => (Effect::Shows, false),
            'C' | 'f' | 'o' => (Effect::Shows, true),
            _ => (Effect::Changes, true),
        };
        options.push((effect, format!("-{flag}")));
        if takes_the_rest {
            break;
        }
    }
    options
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct CommandLine {
    pub(super) dir: PathBuf,
    pub(super) in_file: Vec<String>,
    pub(super) in_variable: Vec<String>,
    pub(super) held_back: Vec<String>,
}

fn folder_of_the_options_file(start: &Path) -> Option<PathBuf> {
    let start = std::path::absolute(start).ok()?;
    for dir in start.ancestors() {
        if dir.join(".rubocop").is_file() {
            return Some(dir.to_path_buf());
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

impl CommandLine {
    pub(super) fn read(dir: &Path, formatting: bool) -> Self {
        let dir = formatting
            .then(|| folder_of_the_options_file(dir))
            .flatten()
            .unwrap_or_else(|| dir.to_path_buf());
        let file = std::fs::read_to_string(dir.join(".rubocop")).unwrap_or_default();
        let variable = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
        Self {
            dir,
            ..Self::parse(&file, &variable, formatting)
        }
    }

    pub(super) fn options_of_a_folder(dir: &Path) -> Vec<String> {
        let file = std::fs::read_to_string(dir.join(".rubocop")).unwrap_or_default();
        let line = Self::parse(&file, "", true);
        let mut options = line.in_file;
        for name in line.held_back {
            if !options.contains(&name) {
                options.push(name);
            }
        }
        options
    }

    fn parse(file: &str, variable: &str, formatting: bool) -> Self {
        let mut line = Self::default();
        for (is_file, text) in [(true, file), (false, variable)] {
            for word in text.split_whitespace() {
                let word = word.trim_matches(['"', '\'']);
                if !word.starts_with('-') {
                    continue;
                }
                for (effect, name) in options_in(word) {
                    line.add(is_file, formatting, effect, name);
                }
            }
        }
        line
    }

    fn add(&mut self, is_file: bool, formatting: bool, effect: Effect, name: String) {
        let holds_back = matches!(effect, Effect::Writes | Effect::Hides)
            || (formatting && effect == Effect::Selects);
        if holds_back && !self.held_back.contains(&name) {
            self.held_back.push(name.clone());
        }
        if !matches!(effect, Effect::Selects | Effect::Changes) {
            return;
        }
        let found = if is_file {
            &mut self.in_file
        } else {
            &mut self.in_variable
        };
        if !found.contains(&name) {
            found.push(name);
        }
    }

    pub(super) const fn changes_results(&self) -> bool {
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

const LINKED_ENTRIES_LOOKED_AT: usize = 20_000;

pub(super) struct Links<'a> {
    pub(super) root: &'a Path,
    pub(super) targets: &'a [PathBuf],
    pub(super) checked: &'a HashSet<&'a Path>,
    pub(super) vendored: bool,
}

impl Links<'_> {
    pub(super) fn skipped(
        &self,
        is_ruby: impl Fn(&Path) -> bool,
        is_left_out: impl Fn(&Path) -> bool,
    ) -> Vec<String> {
        let targets: Vec<PathBuf> = if self.targets.is_empty() {
            vec![self.root.to_path_buf()]
        } else {
            self.targets
                .iter()
                .map(|target| self.root.join(target))
                .collect()
        };
        let walked: Vec<PathBuf> = targets
            .iter()
            .filter(|target| target.is_dir())
            .filter_map(|target| target.canonicalize().ok())
            .collect();
        let mut skipped = Vec::new();
        for target in targets.iter().filter(|target| target.is_dir()) {
            for link in &links_below(target, self.vendored) {
                let Ok(linked) = link.canonicalize() else {
                    continue;
                };
                if walked.iter().any(|dir| linked.starts_with(dir))
                    || self.checked.contains(linked.as_path())
                {
                    continue;
                }
                let holds_ruby = if linked.is_dir() {
                    ignore::WalkBuilder::new(&linked)
                        .build()
                        .flatten()
                        .take(LINKED_ENTRIES_LOOKED_AT)
                        .any(|inside| {
                            let as_linked = inside
                                .path()
                                .strip_prefix(&linked)
                                .map(|rest| link.join(rest));
                            inside.path().is_file()
                                && is_ruby(inside.path())
                                && as_linked.is_ok_and(|path| !is_left_out(&path))
                        })
                } else {
                    is_ruby(link) && !is_left_out(link)
                };
                if holds_ruby && is_listed(target, link) {
                    skipped.push(format!(
                        "skipped: {} (a link to Ruby code outside what rasp checks here, which RuboCop would follow)",
                        crate::engine::relative(self.root, link)
                    ));
                }
            }
        }
        skipped
    }
}

fn links_below(start: &Path, vendored: bool) -> Vec<PathBuf> {
    let mut links = Vec::new();
    let mut folders = vec![start.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if (!kind.is_dir() && !kind.is_symlink())
                || entry.file_name().as_encoded_bytes().starts_with(b".")
            {
                continue;
            }
            let path = entry.path();
            if kind.is_symlink() {
                if !(path.is_dir() && crate::engine::is_pruned_dir(start, &path, vendored)) {
                    links.push(path);
                }
            } else if kind.is_dir() && !crate::engine::is_pruned_dir(start, &path, vendored) {
                folders.push(path);
            }
        }
    }
    links.sort();
    links
}

fn is_listed(start: &Path, path: &Path) -> bool {
    let wanted = path.to_path_buf();
    ignore::WalkBuilder::new(start)
        .filter_entry(move |entry| wanted.starts_with(entry.path()))
        .build()
        .flatten()
        .any(|entry| entry.path() == path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_sorted_by_what_they_do() {
        let shown = CommandLine::parse(
            "--format progress -DES -C false --form=json --profile --memory -fj",
            "--no-color -o out.txt --display-style-guide",
            true,
        );
        assert_eq!(shown, CommandLine::default());

        let writing = CommandLine::parse("-DA --auto --fix-lay", "-x", false);
        assert_eq!(writing.held_back, ["-A", "--auto", "--fix-lay", "-x"]);
        assert!(!writing.changes_results());

        let hiding = CommandLine::parse("--fail-fast --display-only-failed -F", "", false);
        assert_eq!(
            hiding.held_back,
            ["--fail-fast", "--display-only-failed", "-F"]
        );

        let linting = CommandLine::parse("--only Style -l --safe", "-ccfg.yml", false);
        assert_eq!(
            linting.gaps(),
            ["--only and -l and --safe in .rubocop", "-c in RUBOCOP_OPTS"]
        );
        assert_eq!(linting.held_back, Vec::<String>::new());

        let formatting = CommandLine::parse("--only=Style -l --except Style/For", "", true);
        assert_eq!(formatting.held_back, ["--only", "-l"]);
    }
}
