use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;
use twox_hash::XxHash3_128;

use super::cache::Reads;
use super::graph::Node;
use super::programs::Names;
use crate::hooks::git;

const AROUND_A_WORD: &str = "\"'`();&|<>=$";
const SCRIPTS: [&str; 24] = [
    "bash", "bat", "cjs", "cmd", "cts", "fish", "js", "just", "ksh", "lua", "mjs", "mk", "mts",
    "nu", "php", "pl", "ps1", "py", "r", "rb", "sh", "ts", "tsx", "zsh",
];
const RECIPES: [(&str, &[&str]); 2] = [
    ("just", &["justfile", "Justfile", ".justfile"]),
    ("make", &["GNUmakefile", "makefile", "Makefile"]),
];
const RUN_SCRIPTS_OF_A_PACKAGE: [&str; 5] = ["bun", "npm", "pnpm", "yarn", "--run"];
const SHELLS: [&str; 5] = ["bash", "fish", "ksh", "sh", "zsh"];
const BEFORE_A_PROGRAM: [&str; 16] = [
    "!", "command", "do", "elif", "else", "env", "exec", "if", "nice", "nohup", "sudo", "then",
    "time", "until", "while", "xargs",
];
const BEFORE_A_FOLDER: [&str; 5] = ["--cwd", "--dir", "--prefix", "-C", "cd"];
const PACKAGE: &str = "package.json";

const READ_THE_HISTORY: [&str; 11] = [
    "branch",
    "describe",
    "for-each-ref",
    "log",
    "name-rev",
    "rev-list",
    "rev-parse",
    "shortlog",
    "show",
    "symbolic-ref",
    "tag",
];
const READ_THE_TAGS: [&str; 4] = ["describe", "for-each-ref", "name-rev", "tag"];
const READ_THE_BRANCH: [&str; 3] = ["--abbrev-ref", "branch", "symbolic-ref"];
const READ_CHANGES: [&str; 3] = ["--dirty", "diff", "status"];
const READ_THE_TEXTS: [&str; 1] = ["diff"];
const ABOUT_FOLDERS: [&str; 6] = [
    "--absolute-git-dir",
    "--git-common-dir",
    "--git-dir",
    "--is-inside-work-tree",
    "--show-prefix",
    "--show-toplevel",
];

fn words(run: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut is_written = false;
    run.split_inclusive(|sign: char| sign.is_whitespace() || AROUND_A_WORD.contains(sign))
        .filter_map(move |piece| {
            let word = piece.trim_end_matches(|sign: char| {
                sign.is_whitespace() || AROUND_A_WORD.contains(sign)
            });
            let was_written = is_written;
            if !word.is_empty() || piece.ends_with('>') {
                is_written = piece.ends_with('>');
            }
            (!word.is_empty()).then_some((was_written, word))
        })
}

fn extension_of(path: &Path) -> Option<&str> {
    path.extension().and_then(|end| end.to_str())
}

fn plain_file(path: &Path) -> Option<Vec<u8>> {
    path.is_file().then(|| std::fs::read(path).ok()).flatten()
}

fn script(path: &Path) -> Option<Vec<u8>> {
    if !extension_of(path).is_some_and(|end| SCRIPTS.contains(&end)) {
        let mut start = Vec::new();
        let file = path.is_file().then(|| std::fs::File::open(path).ok())??;
        _ = file.take(2).read_to_end(&mut start).ok()?;
        if start != b"#!" {
            return None;
        }
    }
    plain_file(path)
}

fn is_a_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

fn add_text(all: &mut Vec<u8>, name: &str, text: &[u8]) {
    all.extend(name.as_bytes());
    all.push(b'=');
    all.extend(XxHash3_128::oneshot(text).to_le_bytes());
    all.push(0);
}

fn scripts_of_the_package(dir: &Path, root: &Path) -> Option<Json> {
    let folders = dir.ancestors();
    let text = folders
        .take_while(|folder| folder.starts_with(root))
        .find_map(|folder| std::fs::read(folder.join(PACKAGE)).ok())?;
    let mut package: Json = serde_json::from_slice(&text).ok()?;
    Some(package.get_mut("scripts")?.take())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Asked {
    Commit,
    Branch,
    Tags,
    Changes,
    Texts,
}

impl Asked {
    const fn of_git(self) -> &'static [&'static str] {
        match self {
            Self::Commit => &["rev-parse", "HEAD"],
            Self::Branch => &["symbolic-ref", "-q", "HEAD"],
            Self::Tags => &[
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/tags",
            ],
            Self::Changes => &["status", "--porcelain", "--untracked-files=no"],
            Self::Texts => &["diff", "HEAD", "--binary", "--no-ext-diff", "--no-textconv"],
        }
    }
}

fn last_call_inside(line: &str) -> Option<(usize, usize)> {
    if let Some(start) = line.rfind("$(") {
        let end = line.get(start..)?.find(')')?;
        return Some((start, start + end + 1));
    }
    let start = line.find('`')?;
    let end = line.get(start + 1..)?.find('`')?;
    Some((start, start + end + 2))
}

#[derive(Debug, Default)]
struct History(BTreeSet<Asked>);

impl History {
    fn read(&mut self, text: &str) {
        for line in text.lines().filter(|line| !is_a_comment(line)) {
            self.read_line(line);
        }
    }

    fn read_line(&mut self, line: &str) {
        let mut line = line.to_owned();
        while let Some((start, end)) = last_call_inside(&line) {
            let inside = line.get(start..end).unwrap_or_default();
            self.read_calls(inside.trim_matches(['$', '(', ')', '`']));
            line.replace_range(start..end, " ");
        }
        self.read_calls(&line);
    }

    fn read_calls(&mut self, text: &str) {
        for call in text.split(['|', ';', '&', '(', ')', '`']) {
            self.read_call(call);
        }
    }

    fn read_call(&mut self, call: &str) {
        let is_around = |sign: char| sign.is_whitespace() || "\"',[]{}".contains(sign);
        let mut words = call.split(is_around).filter(|word| !word.is_empty());
        if !words.by_ref().any(|word| word == "git") {
            return;
        }
        let words: Vec<&str> = words.collect();
        let has = |known: &[&str]| words.iter().any(|word| known.contains(word));
        if has(&ABOUT_FOLDERS) {
            return;
        }
        let asked = [
            (has(&READ_CHANGES), [Asked::Commit, Asked::Changes]),
            (has(&READ_THE_TEXTS), [Asked::Texts; 2]),
            (has(&READ_THE_HISTORY), [Asked::Commit; 2]),
            (has(&READ_THE_TAGS), [Asked::Tags; 2]),
            (has(&READ_THE_BRANCH), [Asked::Branch; 2]),
        ];
        let asked = asked.iter().filter(|(is_asked, _)| *is_asked);
        self.0.extend(asked.flat_map(|(_, asked)| *asked));
    }

    fn add(&self, all: &mut Vec<u8>, dir: &Path) {
        for asked in &self.0 {
            if let Ok(said) = git::look(dir, asked.of_git()) {
                add_text(all, "git", &said.stdout);
            }
        }
    }
}

fn below(folders: &[PathBuf], word: &str) -> Option<PathBuf> {
    folders
        .iter()
        .rev()
        .map(|folder| folder.join(word))
        .find(|folder| folder.is_dir())
}

fn is_of_a_shell(name: &str, text: &[u8]) -> bool {
    extension_of(Path::new(name)).map_or_else(
        || {
            let first = text.split(|byte| *byte == b'\n').next().unwrap_or_default();
            first.ends_with(b"sh") || memchr::memmem::find(first, b"sh ").is_some()
        },
        |end| SHELLS.contains(&end),
    )
}

pub(super) fn may_be_a_program(word: &str) -> bool {
    word.starts_with(char::is_alphanumeric)
        && word.contains(char::is_alphabetic)
        && word
            .chars()
            .all(|sign| sign.is_alphanumeric() || "_-+.".contains(sign))
}

fn started_by(names: &mut Names, line: &str) {
    for call in line.split(['|', ';', '&', '(', ')', '`', '{', '}']) {
        let words = call
            .trim_start_matches([' ', '\t', '@', '-', '+'])
            .split_whitespace()
            .filter(|word| !word.starts_with('-') && !word.contains('='))
            .map(|word| word.trim_matches(['"', '\'']));
        for word in words {
            if may_be_a_program(word) {
                _ = names.insert(word.to_owned());
            }
            if !BEFORE_A_PROGRAM.contains(&word) {
                break;
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Called {
    seen: Vec<u8>,
    pub(super) programs: Names,
    history: History,
}

impl Called {
    pub(super) fn find(node: &Node, root: &Path) -> Self {
        let run = node.spec.run.as_deref().unwrap_or_default();
        let made = Reads::new(&node.spec.outputs, &[], false).ok();
        let is_made = |word: &str| {
            let name = word.strip_prefix("./").unwrap_or(word);
            made.as_ref().is_some_and(|made| made.file(name))
        };
        let mut called = Self::default();
        called.history.read(run);
        let mut folders = vec![node.dir.clone()];
        let mut is_folder = false;
        let mut runs_a_package = false;
        let mut recipes: Vec<&str> = Vec::new();
        for (is_written, word) in words(run) {
            if std::mem::replace(&mut is_folder, BEFORE_A_FOLDER.contains(&word)) {
                folders.extend(below(&folders, word));
            }
            runs_a_package |= RUN_SCRIPTS_OF_A_PACKAGE.contains(&word);
            let known = RECIPES.iter().filter(|(program, _)| *program == word);
            recipes.extend(known.flat_map(|(_, files)| *files));
            if is_written || is_made(word) {
                continue;
            }
            for text in folders
                .iter()
                .filter_map(|folder| script(&folder.join(word)))
            {
                called.add_script(word, &text);
            }
        }
        for folder in &folders {
            for name in &recipes {
                if let Some(text) = plain_file(&folder.join(name)) {
                    called.add_recipes(name, &text);
                }
            }
            if let Some(scripts) = runs_a_package
                .then(|| scripts_of_the_package(folder, root))
                .flatten()
            {
                called.add_package(&scripts);
            }
        }
        called
    }

    fn add_script(&mut self, name: &str, text: &[u8]) {
        if extension_of(Path::new(name)).is_some_and(|end| ["just", "mk"].contains(&end)) {
            self.add_recipes(name, text);
            return;
        }
        add_text(&mut self.seen, name, text);
        let lines = String::from_utf8_lossy(text);
        self.history.read(&lines);
        if is_of_a_shell(name, text) {
            for line in lines.lines().filter(|line| !is_a_comment(line)) {
                started_by(&mut self.programs, line);
            }
        }
    }

    fn add_recipes(&mut self, name: &str, text: &[u8]) {
        add_text(&mut self.seen, name, text);
        let lines = String::from_utf8_lossy(text);
        for line in lines
            .lines()
            .filter(|line| line.starts_with([' ', '\t']) && !is_a_comment(line))
        {
            started_by(&mut self.programs, line);
        }
    }

    fn add_package(&mut self, scripts: &Json) {
        add_text(&mut self.seen, PACKAGE, scripts.to_string().as_bytes());
        let each = scripts.as_object().into_iter().flatten();
        for script in each.filter_map(|(_, script)| script.as_str()) {
            started_by(&mut self.programs, script);
        }
    }

    pub(super) fn add(&self, all: &mut Vec<u8>, dir: &Path) {
        all.extend(&self.seen);
        self.history.add(all, dir);
    }
}

#[cfg(test)]
mod tests {
    use super::{Asked, History, Names, started_by, words};

    #[test]
    #[cfg(unix)]
    fn a_word_that_is_no_plain_file_is_never_read() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(super::script("/dev/zero".as_ref()), None);
        std::fs::write(dir.path().join("data.bin"), [0; 9]).unwrap();
        std::fs::write(dir.path().join("tea"), "#!/bin/sh\necho 1\n").unwrap();
        std::fs::write(dir.path().join("a.mk"), "a").unwrap();
        assert_eq!(super::script(dir.path()), None);
        assert_eq!(super::script(&dir.path().join("data.bin")), None);
        let read = super::script(&dir.path().join("tea")).unwrap();
        assert_eq!(read, b"#!/bin/sh\necho 1\n");
        assert_eq!(super::script(&dir.path().join("a.mk")).unwrap(), b"a");
    }

    #[test]
    fn a_word_after_an_arrow_is_written_and_not_read() {
        let found: Vec<_> = words("sh a.sh>b.sh && node \"c.js\" 2> log.js | tee d").collect();
        let expected = [
            (false, "sh"),
            (false, "a.sh"),
            (true, "b.sh"),
            (false, "node"),
            (false, "c.js"),
            (false, "2"),
            (true, "log.js"),
            (false, "tee"),
            (false, "d"),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn the_first_word_of_each_call_is_a_program() {
        let mut names = Names::new();
        started_by(
            &mut names,
            "if ! A=1 tea --hot; then env B=2 cup | xargs -n1 spoon; fi; x=$(pot a); ./own",
        );
        let found: Vec<_> = names.iter().map(String::as_str).collect();
        assert_eq!(
            found,
            [
                "cup", "env", "fi", "if", "pot", "spoon", "tea", "then", "xargs"
            ]
        );
        let mut names = Names::new();
        started_by(&mut names, "@-tea hot && \"cup\" cold");
        assert_eq!(names.into_iter().collect::<Vec<_>>(), ["cup", "tea"]);
    }

    #[test]
    fn a_command_that_asks_git_about_the_history_is_seen() {
        let read = |text: &str| {
            let mut history = History::default();
            history.read(text);
            history.0.into_iter().collect::<Vec<_>>()
        };
        let command = "go build -ldflags \"-X main.at=$(git rev-parse HEAD)\"";
        assert_eq!(read(command), [Asked::Commit]);
        assert_eq!(read("spawnSync('git', ['log', '-1'])"), [Asked::Commit]);
        assert_eq!(
            read("git -C . describe --tags --dirty\ngit branch --show-current"),
            [Asked::Commit, Asked::Branch, Asked::Tags, Asked::Changes]
        );
        for command in [
            "git -C \"$(git rev-parse --show-toplevel)\" describe",
            "git -C `git rev-parse --show-toplevel` describe",
            "git -C $(dirname $(git rev-parse --show-toplevel)) describe",
        ] {
            assert_eq!(read(command), [Asked::Commit, Asked::Tags], "{command}");
        }
        assert_eq!(
            read("git diff > patch.txt"),
            [Asked::Commit, Asked::Changes, Asked::Texts]
        );
        for other in [
            "git config user.name",
            "cd $(git rev-parse --show-toplevel) && show",
            "# git log",
            "digit log",
        ] {
            assert_eq!(read(other), [], "{other}");
        }
    }
}
