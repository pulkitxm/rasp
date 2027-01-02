use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::notes::{Notes, Part};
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
const COMMIT: &str = "the commit";
const BRANCH: &str = "the branch that git is on";
const REFERENCES: &str = "a branch or tag in git";
const STAGED: &str = "what is staged in git";
const WITH_A_VALUE: [&str; 2] = ["-C", "-c"];
const THAT_LIST_REFERENCES: [&str; 5] = [
    "for-each-ref",
    "name-rev",
    "reflog",
    "show-branch",
    "show-ref",
];
const WITHOUT_REFERENCES: [&str; 4] = ["ls-files", "stash", "status", "symbolic-ref"];
const ABOUT_ALL_REFERENCES: [&str; 11] = [
    "--all",
    "--branches",
    "--contains",
    "--decorate",
    "--exclude",
    "--glob",
    "--remotes",
    "--simplify-by-decoration",
    "--source",
    "%D",
    "%d",
];

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Asked {
    commit: bool,
    index: bool,
    listed: Listed,
    references: BTreeSet<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Listed {
    #[default]
    Nothing,
    Tags,
    Everything,
}

impl Asked {
    pub(super) fn add(&mut self, other: &Self) {
        self.commit |= other.commit;
        self.index |= other.index;
        self.listed = self.listed.max(other.listed);
        self.references.extend(other.references.iter().cloned());
    }

    pub(super) fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn of(after: &[u8]) -> Option<Self> {
        const ARGUMENTS: usize = 400;
        let is_cut = after.len() > ARGUMENTS;
        let after = after.get(..ARGUMENTS).unwrap_or(after);
        let after = String::from_utf8_lossy(after).replace("\\\n", " ");
        let (call, is_whole) = call(&after);
        let mut words = arguments(call);
        let mut word = words.next()?;
        while word.starts_with('-') {
            if WITH_A_VALUE.contains(&word) {
                _ = words.next()?;
            }
            word = words.next()?;
        }
        let words: Vec<&str> = words.take_while(|word| *word != "--").collect();
        let has = |starts: &[&str]| {
            let mut words = words.iter();
            words.any(|word| starts.iter().any(|start| word.starts_with(start)))
        };
        let is_about_the_place = word == "rev-parse" && has(&ABOUT_THE_PLACE);
        let index = OF_THE_INDEX.contains(&word);
        let lists_the_index = word == "ls-files" && !has(&["--with"]);
        let mut asked = Self {
            commit: index && !lists_the_index || OF_THE_COMMIT.contains(&word),
            index,
            listed: if OF_THE_TAGS.contains(&word) {
                Listed::Tags
            } else {
                Listed::Nothing
            },
            references: BTreeSet::new(),
        };
        if is_about_the_place || asked.is_empty() {
            return None;
        }
        let compares_with_the_remote = match word {
            "status" => {
                !has(&["--porcelain", "--short", "-s", "-z"]) || has(&["--branch", "-b", "-sb"])
            }
            "branch" => !has(&["--show-current"]),
            _ => call.contains("@{"),
        };
        let mut lists_all = compares_with_the_remote || is_cut && !is_whole;
        if !WITHOUT_REFERENCES.contains(&word) {
            lists_all |= THAT_LIST_REFERENCES.contains(&word)
                || ABOUT_ALL_REFERENCES.iter().any(|part| call.contains(part));
            let named = words.iter().filter(|word| !word.starts_with('-'));
            let named = named.filter(|word| !word.contains(['=', '%']));
            let named = named.flat_map(|word| references(word));
            asked.references.extend(named.map(str::to_owned));
        }
        if lists_all {
            asked.commit = true;
            asked.listed = Listed::Everything;
        }
        Some(asked)
    }
}

fn call(after: &str) -> (&str, bool) {
    let start = after
        .strip_prefix(['"', '\'', '`'])
        .and_then(|rest| rest.strip_prefix(')'))
        .unwrap_or(after);
    let (mut depth, mut before, mut quote) = (0_usize, ' ', None);
    for (at, sign) in start.char_indices() {
        let rest = || start.get(at + 1..).unwrap_or_default();
        let is_text = || {
            let line = rest().lines().next().unwrap_or_default();
            quote.is_some_and(|quote| line.contains(quote))
        };
        let ends = match sign {
            '"' | '\'' => {
                quote = match quote {
                    None => Some(sign),
                    Some(open) if open == sign => None,
                    Some(open) => Some(open),
                };
                false
            }
            '(' | '[' => {
                depth += 1;
                false
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                false
            }
            ')' | ']' | ';' | '&' | '|' => !is_text(),
            '\n' => depth == 0 && !rest().trim_start().starts_with('.'),
            '{' => before == ',',
            '.' => is_another_method(rest()),
            _ => false,
        };
        if ends {
            return (start.get(..at).unwrap_or_default(), true);
        }
        if !sign.is_whitespace() {
            before = sign;
        }
    }
    (start, false)
}

fn is_another_method(name: &str) -> bool {
    let end = name.find(|sign: char| !sign.is_ascii_alphanumeric() && sign != '_');
    let (name, rest) = end.and_then(|end| name.split_at_checked(end)).unzip();
    rest.is_some_and(|rest| rest.starts_with('('))
        && name.is_some_and(|name| !["arg", "args"].contains(&name))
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
    static GIT: LazyLock<Finder<'_>> = LazyLock::new(|| Finder::new(b"git"));
    let mut all = Asked::default();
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
            all.add(&asked);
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

    fn note_the_commit(&self, notes: &mut Notes) {
        if !notes.are_wanted() {
            return;
        }
        let head = self.commit_of("HEAD").unwrap_or_default();
        let branch = head.trim().strip_prefix("ref: ");
        let commit = branch.map_or_else(
            || head.clone(),
            |branch| self.commit_of(branch).unwrap_or_default(),
        );
        notes.add(Part::Compared, COMMIT, commit.trim().as_bytes());
        let branch = branch.unwrap_or_default();
        notes.add(Part::Compared, BRANCH, branch.as_bytes());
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

    fn add_all_below(&self, seen: &mut Vec<u8>, top: &str) {
        let mut tags = BTreeSet::new();
        let mut folders = vec![self.common.join(top)];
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
            if name.starts_with(top) && !tags.contains(name) {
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

fn is_no_name(word: &str) -> bool {
    const SHORT_COMMIT: usize = 7;
    let is_a_commit =
        word.len() >= SHORT_COMMIT && word.bytes().all(|sign| sign.is_ascii_hexdigit());
    ["@", "HEAD"].contains(&word) || is_a_commit || word.bytes().all(|sign| sign.is_ascii_digit())
}

fn add_references(repository: &Repository, asked: &Asked, seen: &mut Vec<u8>) {
    let mut listed = asked.listed;
    for word in asked.references.iter().filter(|word| !is_no_name(word)) {
        let is_at_the_top = word.ends_with("_HEAD");
        let mut is_known = is_at_the_top && repository.add(seen, word);
        for kind in ["refs/", "refs/heads/", "refs/tags/", "refs/remotes/"] {
            is_known |= repository.add(seen, &format!("{kind}{word}"));
        }
        if !is_known {
            listed = Listed::Everything;
        }
    }
    match listed {
        Listed::Everything => repository.add_all_below(seen, "refs/"),
        Listed::Tags => repository.add_all_below(seen, "refs/tags/"),
        Listed::Nothing => {}
    }
    repository.add_tables(seen);
    if let Some(shallow) = text_of(&repository.common.join("shallow")) {
        seen.extend(shallow.as_bytes());
    }
}

pub(super) fn state(dir: &Path, asked: &Asked, notes: &mut Notes) -> Vec<u8> {
    let mut seen = Vec::new();
    let Some(repository) = Repository::around(dir).filter(|_| !asked.is_empty()) else {
        return seen;
    };
    if asked.commit {
        repository.note_the_commit(notes);
        _ = repository.add(&mut seen, "HEAD");
        let mut references = Vec::new();
        add_references(&repository, asked, &mut references);
        if !references.is_empty() {
            notes.add(Part::Compared, REFERENCES, &references);
        }
        seen.extend(references);
    }
    if asked.index {
        let entries = crate::hooks::git::look(dir, &["ls-files", "--stage", "-z"]);
        let staged = Sha256::digest(entries.map_or_default(|out| out.stdout));
        notes.add(Part::Compared, STAGED, &staged);
        seen.extend(staged);
    }
    seen
}

#[cfg(test)]
mod tests;
