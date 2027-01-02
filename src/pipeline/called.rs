use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::cache::{Content, Reads};
use super::graph::Node;

const INTERPRETERS: [&str; 26] = [
    ".",
    "bash",
    "bun",
    "dash",
    "deno",
    "fish",
    "ksh",
    "lua",
    "node",
    "perl",
    "php",
    "pwsh",
    "py",
    "python",
    "python3",
    "Rscript",
    "ruby",
    "sh",
    "source",
    "ts-node",
    "tsx",
    "uv",
    "vite-node",
    "zsh",
    "poetry",
    "julia",
];
const BEFORE_A_COMMAND: [&str; 14] = [
    "!", "command", "do", "elif", "else", "env", "exec", "if", "nice", "nohup", "sudo", "then",
    "time", "while",
];
const WITH_A_TEXT: [&str; 7] = [
    "--command",
    "--eval",
    "--print",
    "-Command",
    "-c",
    "-m",
    "-p",
];
const OF_PACKAGES: [&str; 4] = ["bun", "npm", "pnpm", "yarn"];
const MAKEFILES: [&str; 3] = ["GNUmakefile", "makefile", "Makefile"];
const JUSTFILES: [&str; 3] = ["justfile", "Justfile", ".justfile"];

#[derive(Debug)]
pub(super) struct Called {
    pub(super) name: String,
    pub(super) text: Vec<u8>,
}

impl Called {
    pub(super) fn add_to(&self, seen: &mut Vec<u8>) {
        seen.extend(self.name.as_bytes());
        seen.push(0);
        seen.extend(Sha256::digest(&self.text));
    }
}

fn commands(run: &str) -> impl Iterator<Item = Vec<&str>> {
    run.split(|sign| "\n;&|()`".contains(sign)).map(|command| {
        command
            .split_whitespace()
            .map(|word| word.trim_matches(['"', '\'']))
            .filter(|word| !word.is_empty())
            .collect()
    })
}

fn is_an_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|sign| sign.is_ascii_alphanumeric() || sign == '_')
    })
}

fn is_of_a_shell(program: &str) -> bool {
    matches!(program, "bash" | "dash" | "fish" | "ksh" | "sh" | "zsh")
}

fn script_of<'a>(program: &str, words: &[&'a str]) -> Option<&'a str> {
    let mut is_text = false;
    let script = words.iter().find(|word| {
        is_text = is_text
            || WITH_A_TEXT.contains(word)
            || *word == &"-e" && !is_of_a_shell(program)
            || is_of_a_shell(program) && word.starts_with('-') && word.ends_with('c');
        let is_a_verb = matches!(program, "bun" | "deno" | "poetry" | "uv") && *word == &"run";
        is_text || !(word.starts_with('-') || is_a_verb || is_an_assignment(word))
    });
    script.copied().filter(|_| !is_text)
}

#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    File(PathBuf),
    OneOf(PathBuf, &'static [&'static str]),
    Package(PathBuf, Vec<String>),
}

fn wanted(run: &str) -> Vec<Wanted> {
    let mut all = Vec::new();
    let mut dir = PathBuf::new();
    for words in commands(run) {
        let start = words
            .iter()
            .position(|word| !BEFORE_A_COMMAND.contains(word) && !is_an_assignment(word));
        let Some((first, rest)) = start.and_then(|start| words.get(start..)?.split_first()) else {
            continue;
        };
        let program = first.rsplit('/').next().unwrap_or(first);
        if program == "cd" {
            dir.push(rest.first().copied().unwrap_or_default());
            continue;
        }
        if first.contains('/') {
            all.push(Wanted::File(dir.join(first)));
        }
        if INTERPRETERS.contains(&program) {
            let script = script_of(program, rest);
            all.extend(script.map(|script| Wanted::File(dir.join(script))));
        }
        if OF_PACKAGES.contains(&program) {
            let names = rest.iter().filter(|word| !word.starts_with('-'));
            let names = names.map(|name| (*name).to_owned()).collect();
            all.push(Wanted::Package(dir.clone(), names));
        }
        let usual: &[&str] = match program {
            "make" | "gmake" => &MAKEFILES,
            "just" => &JUSTFILES,
            _ => continue,
        };
        let after = |options: &[&str]| {
            let at = rest.iter().position(|word| options.contains(word))?;
            rest.get(at + 1).copied()
        };
        let folder = dir.join(after(&["-C", "--directory"]).unwrap_or_default());
        let named = after(&["-f", "--file", "--justfile"]);
        all.push(match named {
            Some(file) => Wanted::File(folder.join(file)),
            None => Wanted::OneOf(folder, usual),
        });
    }
    all
}

fn plain(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?.to_owned()),
            Component::CurDir => {}
            Component::ParentDir if parts.last().is_some_and(|last| last != "..") => {
                drop(parts.pop());
            }
            Component::ParentDir => parts.push("..".to_owned()),
            Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    Some(parts.join("/"))
}

struct Package {
    dir: PathBuf,
    scripts: serde_json::Value,
}

impl Package {
    fn around(node: &Node, root: &Path, dir: &Path) -> Option<Self> {
        let start = node.dir.join(plain(dir)?);
        let mut folders = start.ancestors().take_while(|dir| dir.starts_with(root));
        let (dir, text) = folders.find_map(|dir| {
            let text = rasp_write::own_file(&dir.join("package.json"))?;
            Some((dir.to_path_buf(), text))
        })?;
        let mut package: serde_json::Value = serde_json::from_slice(&text).ok()?;
        let scripts = package.get_mut("scripts")?.take();
        Some(Self { dir, scripts })
    }

    fn called(&self, names: &[String]) -> Vec<String> {
        names
            .iter()
            .flat_map(|name| ["pre", "", "post"].map(|when| format!("{when}{name}")))
            .filter_map(|name| Some(self.scripts.get(name)?.as_str()?.to_owned()))
            .collect()
    }
}

fn is_a_shell_script(name: &str, text: &[u8]) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    let first = text.split(|byte| *byte == b'\n').next().unwrap_or_default();
    is_of_a_shell(end) || first.starts_with(b"#!") && first.ends_with(b"sh")
}

struct Search<'a> {
    node: &'a Node,
    root: &'a Path,
    content: &'a Content,
    made: Reads,
    next: Vec<(String, PathBuf)>,
    seen: BTreeSet<String>,
    all: Vec<Called>,
}

impl Search<'_> {
    fn is_an_input(&self, name: &str) -> bool {
        let files = &self.content.files;
        files
            .binary_search_by(|file| file.as_str().cmp(name))
            .is_ok()
    }

    fn is_beside(&self, name: &str) -> bool {
        let beside = &self.content.beside;
        name.starts_with("../")
            || beside
                .binary_search_by(|file| file.as_str().cmp(name))
                .is_ok()
    }

    fn read(&mut self, path: &Path, dir: &Path) -> bool {
        let Some(name) = plain(path) else {
            return false;
        };
        let is_an_input = self.is_an_input(&name);
        if !is_an_input && (self.made.file(&name) || !self.is_beside(&name)) {
            return false;
        }
        if !self.seen.insert(name.clone()) || is_an_input && self.content.beside.is_empty() {
            return true;
        }
        let Some(text) = rasp_write::own_file(&self.node.dir.join(&name)) else {
            return false;
        };
        if is_a_shell_script(&name, &text) {
            let script = String::from_utf8_lossy(&text).into_owned();
            self.next.push((script, dir.to_path_buf()));
        }
        if !is_an_input {
            self.all.push(Called { name, text });
        }
        true
    }

    fn read_package(&mut self, dir: &Path, names: &[String]) {
        let Some(package) = Package::around(self.node, self.root, dir) else {
            return;
        };
        let called = package.called(names);
        if called.is_empty() {
            return;
        }
        let path = package.dir.join("package.json");
        let is_an_input = path
            .strip_prefix(&self.node.dir)
            .ok()
            .and_then(plain)
            .is_some_and(|name| self.is_an_input(&name));
        let text = package.scripts.to_string();
        if self.seen.insert(path.to_string_lossy().into_owned()) && !is_an_input {
            self.all.push(Called {
                name: "package.json".to_owned(),
                text: text.into_bytes(),
            });
        }
        let Ok(dir) = package.dir.strip_prefix(&self.node.dir) else {
            return;
        };
        for script in called {
            if self.seen.insert(format!("{} {script}", dir.display())) {
                self.next.push((script, dir.to_path_buf()));
            }
        }
    }
}

pub(super) fn of(node: &Node, root: &Path, content: &Content) -> Vec<Called> {
    const MOST: usize = 64;
    let Ok(made) = Reads::new(&node.spec.outputs, &[], false) else {
        return Vec::new();
    };
    let run = node.spec.run.clone().unwrap_or_default();
    let mut search = Search {
        node,
        root,
        content,
        made,
        next: vec![(run, PathBuf::new())],
        seen: BTreeSet::new(),
        all: Vec::new(),
    };
    while search.seen.len() < MOST
        && let Some((text, dir)) = search.next.pop()
    {
        for wanted in wanted(&text) {
            match wanted {
                Wanted::File(path) => _ = search.read(&dir.join(path), &dir),
                Wanted::OneOf(folder, names) => {
                    _ = names
                        .iter()
                        .any(|name| search.read(&dir.join(&folder).join(name), &dir));
                }
                Wanted::Package(folder, names) => search.read_package(&dir.join(folder), &names),
            }
        }
    }
    search.all
}

#[cfg(test)]
mod tests;
