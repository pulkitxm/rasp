use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::programs;

const OF_THE_COMMIT: [&str; 20] = [
    "archive",
    "blame",
    "branch",
    "cat-file",
    "describe",
    "diff-tree",
    "for-each-ref",
    "log",
    "ls-tree",
    "merge-base",
    "name-rev",
    "reflog",
    "rev-list",
    "rev-parse",
    "shortlog",
    "show",
    "show-branch",
    "show-ref",
    "symbolic-ref",
    "tag",
];
const OF_THE_INDEX: [&str; 6] = [
    "diff",
    "diff-files",
    "diff-index",
    "ls-files",
    "stash",
    "status",
];
const OF_THE_TAGS: [&str; 5] = ["describe", "for-each-ref", "log", "show-ref", "tag"];
const ABOUT_THE_PLACE: [&str; 8] = [
    "--absolute-git-dir",
    "--git-common-dir",
    "--git-dir",
    "--git-path",
    "--is-",
    "--show-cdup",
    "--show-prefix",
    "--show-toplevel",
];
const WITH_A_VALUE: [&str; 2] = ["-C", "-c"];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Asked {
    commit: bool,
    index: bool,
    tags: bool,
}

impl Asked {
    pub(super) const fn add(&mut self, other: Self) {
        self.commit |= other.commit;
        self.index |= other.index;
        self.tags |= other.tags;
    }

    pub(super) fn is_empty(self) -> bool {
        self == Self::default()
    }

    fn of(after: &[u8]) -> Option<Self> {
        const ARGUMENTS: usize = 200;
        let after = after.get(..ARGUMENTS).unwrap_or(after);
        let after = String::from_utf8_lossy(after);
        let line = after.split(['\n', ';', '&', '|']).next()?;
        let mut words = arguments(line);
        let mut word = words.next()?;
        while word.starts_with('-') {
            if WITH_A_VALUE.contains(&word) {
                _ = words.next()?;
            }
            word = words.next()?;
        }
        let is_about_the_place = word == "rev-parse"
            && words.any(|word| ABOUT_THE_PLACE.iter().any(|start| word.starts_with(start)));
        let index = OF_THE_INDEX.contains(&word);
        let asked = Self {
            commit: index || OF_THE_COMMIT.contains(&word),
            index,
            tags: OF_THE_TAGS.contains(&word),
        };
        (!is_about_the_place && !asked.is_empty()).then_some(asked)
    }
}

fn arguments(line: &str) -> impl Iterator<Item = &str> {
    line.split(|sign: char| sign.is_whitespace() || "\"'`,()[]{}\\".contains(sign))
        .filter(|word| !word.is_empty() && !matches!(*word, ".arg" | ".args" | "args:"))
}

fn is_of_a_test(name: &str) -> bool {
    let (folders, file) = name.rsplit_once('/').unwrap_or(("", name));
    let is_a_folder_of_tests = |folder: &str| {
        [
            "__tests__",
            "e2e",
            "fixtures",
            "spec",
            "test",
            "testdata",
            "tests",
        ]
        .contains(&folder)
    };
    folders.split('/').any(is_a_folder_of_tests)
        || [".test.", ".spec.", "_test.", "_spec."]
            .iter()
            .any(|part| file.contains(part))
        || file.starts_with("test_")
}

pub(super) fn asked_in_the_command(run: &str) -> Asked {
    asked(run.as_bytes(), |_| true)
}

pub(super) fn asked_in(name: &str, text: &[u8]) -> Asked {
    let may_ask = OnceCell::new();
    asked(text, |at| {
        programs::starts(name, text, "git", at)
            && *may_ask.get_or_init(|| programs::may_start_programs(name) && !is_of_a_test(name))
    })
}

fn asked(text: &[u8], is_started: impl Fn(usize) -> bool) -> Asked {
    let mut all = Asked::default();
    static GIT: LazyLock<Finder<'_>> = LazyLock::new(|| Finder::new(b"git"));
    for at in GIT.find_iter(text) {
        let before = at.checked_sub(1).and_then(|at| text.get(at));
        let is_inside =
            before.is_some_and(|byte| byte.is_ascii_alphanumeric() || b"_-.@".contains(byte));
        let after = text.get(at + 3..).unwrap_or_default();
        let is_a_word = after
            .first()
            .is_some_and(|next| next.is_ascii_whitespace() || b"\"'`".contains(next));
        if is_inside || !is_a_word {
            continue;
        }
        if let Some(asked) = Asked::of(after).filter(|_| is_started(at)) {
            all.add(asked);
        }
    }
    all
}

struct Repository {
    own: PathBuf,
    common: PathBuf,
    packed: OnceCell<String>,
}

fn text_of(file: &Path) -> Option<String> {
    let is_a_file = rasp_write::metadata(file).is_ok_and(|meta| meta.is_file());
    is_a_file.then(|| rasp_write::own_utf8(file)).flatten()
}

impl Repository {
    fn around(dir: &Path) -> Option<Self> {
        let named = dir
            .ancestors()
            .map(|folder| folder.join(".git"))
            .find(|git| git.exists())?;
        let own = if named.is_dir() {
            named
        } else {
            let link = text_of(&named)?;
            named.with_file_name(link.strip_prefix("gitdir:")?.trim())
        };
        let common = text_of(&own.join("commondir"))
            .map_or_else(|| own.clone(), |common| own.join(common.trim()));
        Some(Self {
            own,
            common,
            packed: OnceCell::new(),
        })
    }

    fn packed(&self) -> &str {
        let read = || text_of(&self.common.join("packed-refs")).unwrap_or_default();
        self.packed.get_or_init(read)
    }

    fn commit_of(&self, name: &str) -> Option<String> {
        [&self.own, &self.common]
            .iter()
            .find_map(|dir| text_of(&dir.join(name)))
            .or_else(|| {
                let mut lines = self
                    .packed()
                    .lines()
                    .filter_map(|line| line.split_once(' '));
                let (commit, _) = lines.find(|(_, packed)| *packed == name)?;
                Some(commit.to_owned())
            })
    }

    fn add(&self, seen: &mut Vec<u8>, name: &str) -> bool {
        let Some(commit) = self.commit_of(name) else {
            return false;
        };
        for part in [name, commit.trim()] {
            seen.extend(part.as_bytes());
            seen.push(0);
        }
        if let Some(next) = commit.trim().strip_prefix("ref: ") {
            _ = self.add(seen, next);
        }
        true
    }

    fn add_tags(&self, seen: &mut Vec<u8>) {
        let mut tags = BTreeSet::new();
        let mut folders = vec![self.common.join("refs/tags")];
        while let Some(folder) = folders.pop() {
            for path in programs::listed(&folder) {
                if path.is_dir() {
                    folders.push(path);
                } else if let Ok(name) = path.strip_prefix(&self.common) {
                    _ = tags.insert(name.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        for tag in &tags {
            _ = self.add(seen, tag);
        }
        for line in self.packed().lines() {
            let name = line.split_once(' ').map_or("", |(_, name)| name);
            if name.starts_with("refs/tags/") && !tags.contains(name) {
                seen.extend(line.as_bytes());
                seen.push(0);
            }
        }
    }

    fn add_tables(&self, seen: &mut Vec<u8>) {
        for table in programs::listed(&self.common.join("reftable")) {
            seen.extend(programs::name_of(&table).as_bytes());
            seen.push(0);
        }
    }
}

fn references(run: &str) -> impl Iterator<Item = &str> {
    run.split(|sign: char| sign.is_whitespace() || "\"'`();&|<>=$^~:{}[]*?\\".contains(sign))
        .flat_map(|word| word.split(".."))
        .map(|word| word.trim_matches(|sign| matches!(sign, '.' | '/')))
        .filter(|word| !word.is_empty() && !word.starts_with('-'))
}

pub(super) fn state(dir: &Path, asked: Asked, run: &str) -> Vec<u8> {
    let mut seen = Vec::new();
    let Some(repository) = Repository::around(dir).filter(|_| !asked.is_empty()) else {
        return seen;
    };
    _ = repository.add(&mut seen, "HEAD");
    for word in references(run) {
        _ = ["", "heads/", "tags/", "remotes/"]
            .iter()
            .any(|kind| repository.add(&mut seen, &format!("refs/{kind}{word}")));
    }
    if asked.tags {
        repository.add_tags(&mut seen);
    }
    repository.add_tables(&mut seen);
    if let Some(shallow) = text_of(&repository.common.join("shallow")) {
        seen.extend(shallow.as_bytes());
    }
    if asked.index {
        let entries = crate::hooks::git::look(dir, &["ls-files", "--stage", "-z"]);
        seen.extend(Sha256::digest(entries.map_or_default(|out| out.stdout)));
    }
    seen
}

#[cfg(test)]
mod tests;
