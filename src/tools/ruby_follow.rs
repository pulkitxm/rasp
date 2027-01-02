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
    "--init",
    "--regenerate-todo",
    "--safe-auto-correct",
    "--safe-autocorrect",
];

const SELECTS: &[&str] = &["--lint", "--only"];

const REPLACES_EXCLUDES: &[(&str, &str)] = &[
    ("-c", "-c"),
    ("--con", "--config"),
    ("--force-d", "--force-default-config"),
];

const IGNORES_PARENTS: &[(&str, &str)] = &[("--ignore-p", "--ignore-parent-exclusion")];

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

pub(super) const OPTIONS_FILE: &str = ".rubocop";

impl CommandLine {
    pub(super) fn for_lint(project: &Path) -> Self {
        Self::read(project, false)
    }

    pub(super) fn for_fmt(run_folder: &Path, project: &Path) -> Self {
        let mut nearest = None;
        for dir in super::rubocop::folders_of_the_project(run_folder) {
            let line = Self::read(dir, true);
            if !line.in_file.is_empty() {
                return line;
            }
            _ = nearest.get_or_insert(line);
        }
        nearest
            .filter(|line| line.in_variable.is_empty())
            .unwrap_or_else(|| Self::read(project, true))
    }

    fn read(dir: &Path, formatting: bool) -> Self {
        let file = rasp_write::own_file(&dir.join(OPTIONS_FILE)).unwrap_or_default();
        let file = String::from_utf8_lossy(&file);
        let variable = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
        Self {
            dir: dir.to_path_buf(),
            ..Self::parse(&file, &variable, formatting)
        }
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

    fn names_one_of(&self, options: &[(&str, &str)]) -> bool {
        let is_listed = |name: &String| {
            options
                .iter()
                .any(|(shortest, full)| name.starts_with(shortest) && full.starts_with(&**name))
        };
        self.in_file.iter().chain(&self.in_variable).any(is_listed)
    }

    pub(super) fn replaces_the_excludes(&self) -> bool {
        self.names_one_of(REPLACES_EXCLUDES)
    }

    pub(super) fn ignores_parents(&self) -> bool {
        self.names_one_of(IGNORES_PARENTS)
    }

    pub(super) const fn changes_results(&self) -> bool {
        !self.in_file.is_empty() || !self.in_variable.is_empty()
    }

    pub(super) fn source_of_gaps(&self) -> PathBuf {
        self.dir.join(if self.in_file.is_empty() {
            "RUBOCOP_OPTS"
        } else {
            OPTIONS_FILE
        })
    }

    pub(super) fn gaps(&self, options_file: &str) -> Vec<String> {
        [
            (options_file, &self.in_file),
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
                let Ok(linked) = rasp_write::canonicalize(link) else {
                    continue;
                };
                if walked.iter().any(|dir| linked.starts_with(dir))
                    || self.checked.contains(linked.as_path())
                {
                    continue;
                }
                let holds_ruby = if linked.is_dir() {
                    holds(&linked, |inside| {
                        let as_linked = inside.strip_prefix(&linked).map(|rest| link.join(rest));
                        rasp_write::is_file(inside)
                            && is_ruby(inside)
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

fn holds(folder: &Path, is_wanted: impl Fn(&Path) -> bool) -> bool {
    let looked = rasp_write::once_a_file_is_free(|| {
        let mut refused = None;
        let found = rasp_grep::ignore::WalkBuilder::new(folder)
            .build()
            .filter_map(|entry| match entry {
                Err(error) if error.refusal().is_some() => {
                    refused = error.refusal();
                    None
                }
                entry => crate::skipped::or_walk_error(entry.map_err(crate::skipped::of_our_walk)),
            })
            .take(LINKED_ENTRIES_LOOKED_AT)
            .any(|inside| is_wanted(inside.path()));
        refused.filter(|_| !found).map_or(Ok(found), Err)
    });
    rasp_write::named(folder, looked).unwrap_or(false)
}

fn links_below(start: &Path, vendored: bool) -> Vec<PathBuf> {
    let mut links = Vec::new();
    let mut folders = vec![start.to_path_buf()];
    while !folders.is_empty() {
        let found = crate::engine::spread(&folders, |folder| {
            links_and_folders_in(folder, start, vendored)
        });
        folders.clear();
        for (linked, below) in found {
            links.extend(linked);
            folders.extend(below);
        }
    }
    links.sort();
    links
}

fn links_and_folders_in(
    folder: &Path,
    start: &Path,
    vendored: bool,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut links = Vec::new();
    let mut folders = Vec::new();
    let Ok(entries) = crate::skipped::named(folder, rasp_write::list(folder)) else {
        return (links, folders);
    };
    for entry in entries {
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
    (links, folders)
}

fn is_listed(start: &Path, path: &Path) -> bool {
    let wanted = path.to_path_buf();
    let mut walk = rasp_grep::ignore::WalkBuilder::new(start);
    _ = walk.filter_entry(move |entry| wanted.starts_with(entry.path()));
    crate::skipped::walked(&walk)
        .iter()
        .any(|entry| entry.path() == path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn links_are_found_in_every_folder_and_come_sorted() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        for dir in ["a/deep/er", "b", ".hidden"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for name in ["z", "a/deep/er/x", "a/y", "b/w", ".hidden/v", ".u"] {
            std::os::unix::fs::symlink("/nowhere", root.join(name)).unwrap();
        }
        let found: Vec<String> = links_below(root, false)
            .iter()
            .map(|path| crate::engine::relative(root, path))
            .collect();
        assert_eq!(found, ["a/deep/er/x", "a/y", "b/w", "z"]);
    }

    #[test]
    fn options_are_sorted_by_what_they_do() {
        let shown = CommandLine::parse(
            "--format progress -DES -C false --form=json --profile --memory -fj",
            "--no-color -o out.txt --display-style-guide",
            true,
        );
        assert_eq!(shown, CommandLine::default());

        for (options, replaces) in [
            ("--config a.yml", true),
            ("--conf=a.yml", true),
            ("-ca.yml", true),
            ("--force-default-config", true),
            ("--ignore-parent", false),
            ("--force-exclusion --ignore-disable-comments", false),
            ("--only Style --color", false),
        ] {
            let line = CommandLine::parse(options, "", false);
            assert_eq!(line.replaces_the_excludes(), replaces, "{options}");
            assert_eq!(line.ignores_parents(), options == "--ignore-parent");
            let line = CommandLine::parse("", options, false);
            assert_eq!(line.replaces_the_excludes(), replaces, "{options}");
        }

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
            linting.gaps(".rubocop"),
            ["--only and -l and --safe in .rubocop", "-c in RUBOCOP_OPTS"]
        );
        assert_eq!(linting.held_back, Vec::<String>::new());

        let formatting = CommandLine::parse("--only=Style -l --except Style/For", "", true);
        assert_eq!(formatting.held_back, ["--only", "-l"]);
    }
}
