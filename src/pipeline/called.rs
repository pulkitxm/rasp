use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::cache::{Content, Reads};
use super::graph::Node;
use super::notes::{self, Notes, Part};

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

const MOST: usize = 256;
const MOST_IN_A_SCRIPT: usize = 1 << 20;

#[derive(Debug)]
pub(super) struct Called {
    pub(super) name: String,
    pub(super) text: Vec<u8>,
    path: PathBuf,
}

impl Called {
    pub(super) fn add_to(&self, seen: &mut Vec<u8>) {
        seen.extend(self.name.as_bytes());
        seen.push(0);
        seen.extend(Sha256::digest(&self.text));
    }

    pub(super) fn note(&self, root: &Path, notes: &mut Notes) {
        if notes.are_wanted() {
            let path = notes::below(root, "", &self.path.to_string_lossy());
            notes.add(Part::Called, &super::place_of(root, &path), &self.text);
        }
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
    Module(PathBuf, String),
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
        if program.starts_with("python") || program == "py" || program == "uv" {
            let at = rest.iter().position(|word| word == &"-m");
            let module = at.and_then(|at| rest.get(at + 1));
            all.extend(module.map(|name| Wanted::Module(dir.clone(), (*name).to_owned())));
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

const SCRIPTS_OF_NODE: [&str; 8] = ["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];
const SCRIPTS: [&str; 12] = [
    "bash", "fish", "ksh", "lua", "mk", "php", "pl", "ps1", "py", "rb", "sh", "zsh",
];

fn end_of(name: &str) -> &str {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.rsplit_once('.').map_or("", |(_, end)| end)
}

fn modules_of_python(script: &str) -> Vec<String> {
    let mut all = Vec::new();
    for line in script.lines() {
        let words: Vec<&str> = line
            .split(|sign: char| sign.is_whitespace() || ",();#".contains(sign))
            .filter(|word| !word.is_empty())
            .collect();
        match words.as_slice() {
            ["import", names @ ..] => {
                let names = names.iter().take_while(|name| **name != "as");
                all.extend(names.map(|name| (*name).to_owned()));
            }
            ["from", module, "import", names @ ..] => {
                all.push((*module).to_owned());
                let dot = if module.ends_with('.') { "" } else { "." };
                let inner = names.iter().map(|name| format!("{module}{dot}{name}"));
                all.extend(inner);
            }
            _ => {}
        }
    }
    all
}

fn files_of_a_module(module: &str) -> Vec<String> {
    let name = module.trim_start_matches('.');
    let up = module.len() - name.len();
    let mut path = "../".repeat(up.saturating_sub(1));
    path.push_str(&name.replace('.', "/"));
    ["/__main__.py", "/__init__.py", ".py"]
        .map(|end| format!("{path}{end}"))
        .into()
}

fn files_of_an_import(name: &str) -> Vec<String> {
    let stem = name
        .strip_suffix(".js")
        .or_else(|| name.strip_suffix(".mjs"))
        .or_else(|| name.strip_suffix(".cjs"));
    let with_an_end = |stem: &str, before: &str| {
        let ends = SCRIPTS_OF_NODE.iter().chain(&["json"]);
        ends.map(|end| format!("{stem}{before}.{end}"))
            .collect::<Vec<_>>()
    };
    std::iter::once(name.to_owned())
        .chain(with_an_end(stem.unwrap_or(name), ""))
        .chain(with_an_end(name, "/index"))
        .collect()
}

fn words_that_are_read(text: &str) -> impl Iterator<Item = &str> {
    let mut is_written = false;
    text.split_whitespace().filter_map(move |word| {
        let was_written = std::mem::take(&mut is_written);
        let is_an_option = word == "-o" || word.starts_with("--out");
        is_written = is_an_option && !word.contains('=') || word.ends_with('>');
        let read = word.split('>').next().unwrap_or(word);
        (!was_written && !is_an_option).then_some(read)
    })
}

fn named_scripts(text: &str) -> BTreeSet<&str> {
    let is_end = |sign: char| "\"'`();&|<=,".contains(sign);
    words_that_are_read(text)
        .flat_map(|word| word.split(is_end))
        .map(|word| {
            let is_behind_a_value = word.starts_with(['$', '/', '@']);
            let below = word.split_once('/').filter(|_| is_behind_a_value);
            below.map_or(word, |(_, below)| below)
        })
        .filter(|word| {
            let end = end_of(word);
            SCRIPTS.contains(&end) || SCRIPTS_OF_NODE.contains(&end)
        })
        .filter(|word| !word.contains(['$', '*', '{', '\\', ':']))
        .collect()
}

fn imports_of_node(text: &str) -> BTreeSet<&str> {
    text.split(['"', '\'', '`', '\n'])
        .filter(|name| name.starts_with("./") || name.starts_with("../"))
        .collect()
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
        if self.seen.len() >= MOST {
            return false;
        }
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
        let path = self.node.dir.join(&name);
        let Some(text) = rasp_write::own_file(&path) else {
            return false;
        };
        let is_of_a_shell = is_a_shell_script(&name, &text);
        let script = String::from_utf8_lossy(&text).into_owned();
        if script.len() <= MOST_IN_A_SCRIPT {
            self.follow(&name, &script, dir);
        }
        if is_of_a_shell {
            self.next.push((script, dir.to_path_buf()));
        }
        if !is_an_input {
            self.all.push(Called { name, text, path });
        }
        true
    }

    fn follow(&mut self, name: &str, script: &str, dir: &Path) {
        let folder = Path::new(name).parent().unwrap_or_else(|| Path::new(""));
        let end = end_of(name);
        let named = if SCRIPTS_OF_NODE.contains(&end) {
            let imports = imports_of_node(script);
            imports.into_iter().map(files_of_an_import).collect()
        } else if end == "py" {
            let modules = modules_of_python(script);
            modules.iter().map(|name| files_of_a_module(name)).collect()
        } else {
            Vec::new()
        };
        for files in named {
            for file in files {
                if self.read(&folder.join(file), dir) {
                    break;
                }
            }
        }
        for file in named_scripts(script) {
            _ = self.read(&dir.join(file), dir) || self.read(&folder.join(file), dir);
        }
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
                path,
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
        for file in named_scripts(&text) {
            _ = search.read(&dir.join(file), &dir);
        }
        for wanted in wanted(&text) {
            match wanted {
                Wanted::File(path) => _ = search.read(&dir.join(path), &dir),
                Wanted::OneOf(folder, names) => {
                    _ = names
                        .iter()
                        .any(|name| search.read(&dir.join(&folder).join(name), &dir));
                }
                Wanted::Module(folder, name) => {
                    for file in files_of_a_module(&name) {
                        _ = search.read(&dir.join(&folder).join(file), &dir);
                    }
                }
                Wanted::Package(folder, names) => search.read_package(&dir.join(folder), &names),
            }
        }
    }
    search.all
}

#[cfg(test)]
mod tests;
