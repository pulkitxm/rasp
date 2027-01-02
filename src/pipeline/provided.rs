use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::around::Around;
use super::cache::Cache;
use super::graph::{Graph, Node};
use super::programs::{self, Names, Tool, Tools};

const MOST_TEXTS: usize = 32;
const MOST_INPUTS: usize = 64;

const SCRIPTS: [&str; 11] = [
    "bash", "bat", "cmd", "fish", "just", "ksh", "mk", "nu", "ps1", "sh", "zsh",
];
const LISTS: [&str; 10] = [
    ".mise.toml",
    ".tool-versions",
    "Aptfile",
    "Brewfile",
    "GNUmakefile",
    "Justfile",
    "Makefile",
    "justfile",
    "makefile",
    "mise.toml",
];
const LISTS_OF_PACKAGES: [&str; 2] = ["constraints", "requirements"];

const OF_NODE: [&str; 4] = ["bun", "npm", "pnpm", "yarn"];
const DURING_AN_INSTALLATION: [&str; 4] = ["install", "postinstall", "preinstall", "prepare"];

const BROWSERS: [&str; 7] = [
    "chrome",
    "chromedriver",
    "chromium",
    "firefox",
    "geckodriver",
    "msedge",
    programs::BROWSERS,
];
const KEEP_THEIR_OWN_BROWSERS: [&str; 4] = ["cypress", "patchright", "playwright", "puppeteer"];

const START_ANOTHER: [&str; 30] = [
    "!", "bash", "bundle", "command", "dash", "do", "doas", "elif", "else", "env", "exec", "if",
    "mise", "nice", "nohup", "poetry", "run", "sh", "stdbuf", "sudo", "then", "time", "timeout",
    "type", "until", "uv", "which", "while", "xargs", "xvfb-run",
];

const ENDS_ON_WINDOWS: [&str; 4] = ["bat", "cmd", "exe", "ps1"];

fn stem(name: &str) -> &str {
    name.rsplit_once('.')
        .filter(|(_, end)| {
            ENDS_ON_WINDOWS
                .iter()
                .any(|known| end.eq_ignore_ascii_case(known))
        })
        .map_or(name, |(stem, _)| stem)
}

const fn is_around_a_word(sign: char) -> bool {
    sign.is_whitespace()
        || matches!(
            sign,
            '"' | '\'' | '`' | '(' | ')' | ';' | '&' | '|' | '<' | '>' | '=' | '$'
        )
}

fn command_in(part: &str) -> Vec<String> {
    let words = part.split(|sign: char| sign.is_whitespace() || "\"'".contains(sign));
    let mut words = words.filter(|word| !word.is_empty()).skip_while(|word| {
        START_ANOTHER.contains(word)
            || word.starts_with('-')
            || word.contains('=')
            || word.starts_with(|first: char| first.is_ascii_digit())
    });
    let Some(first) = words.next() else {
        return Vec::new();
    };
    let subcommand = words.next().filter(|_| first == "cargo");
    let subcommand = subcommand.map(|word| format!("cargo-{word}"));
    std::iter::once(first.to_owned())
        .chain(subcommand)
        .collect()
}

fn commands_in(run: &str) -> Names {
    run.split(|sign: char| "\n;&|(){}`".contains(sign))
        .flat_map(command_in)
        .filter(|word| word.starts_with(char::is_alphabetic))
        .collect()
}

fn names_the_word(line: &str, word: &str) -> bool {
    let is_in_a_word = |sign: char| sign.is_alphanumeric() || "_-+".contains(sign);
    let is_the_same = |found: &str| {
        if cfg!(windows) {
            found.eq_ignore_ascii_case(word)
        } else {
            found == word
        }
    };
    line.split(|sign| !is_in_a_word(sign)).any(is_the_same)
}

fn read(path: &Path) -> Option<String> {
    let text = std::fs::read(path).ok()?;
    let is_binary = memchr::memchr(0, &text).is_some();
    (!is_binary).then(|| String::from_utf8_lossy(&text).into_owned())
}

fn last_of(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn end_of(name: &str) -> &str {
    last_of(name).rsplit_once('.').map_or("", |(_, end)| end)
}

fn is_a_script(name: &str, text: &str) -> bool {
    SCRIPTS.contains(&end_of(name)) || text.starts_with("#!")
}

fn says_what_to_install(name: &str, text: &str) -> bool {
    let last = last_of(name);
    let is_a_list = end_of(last) == "txt"
        && !LISTS_OF_PACKAGES
            .iter()
            .any(|packages| last.contains(packages));
    LISTS.contains(&last) || is_a_list || is_a_script(name, text)
}

fn scripts_of_the_package(dir: &Path, run: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Manifest {
        #[serde(default)]
        scripts: BTreeMap<String, String>,
    }
    let words: Names = run.split(is_around_a_word).map(ToOwned::to_owned).collect();
    if !OF_NODE.iter().any(|name| words.contains(*name)) {
        return Vec::new();
    }
    let text = read(&dir.join("package.json")).unwrap_or_default();
    let manifest = serde_json::from_str::<Manifest>(&text);
    let scripts = manifest.map_or_default(|manifest| manifest.scripts);
    let is_run = |name: &str| {
        let bare = name
            .strip_prefix("pre")
            .or_else(|| name.strip_prefix("post"));
        words.contains(name)
            || bare.is_some_and(|bare| words.contains(bare))
            || DURING_AN_INSTALLATION.contains(&name)
    };
    let scripts = scripts.into_iter().filter(|(name, _)| is_run(name));
    scripts.map(|(_, script)| script).collect()
}

struct Texts {
    known: BTreeSet<PathBuf>,
    all: Vec<(PathBuf, String, String)>,
}

impl Texts {
    fn add(&mut self, path: &Path, is_wanted: impl Fn(&str, &str) -> bool) {
        if self.all.len() >= MOST_TEXTS || !path.is_file() || self.known.contains(path) {
            return;
        }
        let name = programs::name_of(path);
        if let Some(text) = read(path).filter(|text| is_wanted(&name, text)) {
            let folder = path.parent().unwrap_or(path).to_path_buf();
            _ = self.known.insert(path.to_path_buf());
            self.all.push((folder, name, text));
        }
    }

    fn follow(&mut self, dir: &Path) {
        let mut at = 0;
        while let Some((folder, _, text)) = self.all.get(at).cloned() {
            let is_the_command = folder.as_os_str().is_empty();
            for word in text.split(is_around_a_word) {
                if word.is_empty() || !is_the_command && !word.contains(['.', '/']) {
                    continue;
                }
                let below = word.split_once('/').map(|(_, below)| below);
                for name in std::iter::once(word).chain(below) {
                    self.add(&dir.join(name), |name, text| {
                        is_the_command || is_a_script(name, text)
                    });
                    if !is_the_command {
                        self.add(&folder.join(name), is_a_script);
                    }
                }
            }
            at += 1;
        }
    }
}

fn texts_of(node: &Node, files: &[String]) -> Vec<(String, String)> {
    let run = node.spec.run.clone().unwrap_or_default();
    let of_the_command = |text: String| (PathBuf::new(), String::new(), text);
    let mut texts = Texts {
        known: BTreeSet::new(),
        all: std::iter::once(run.clone())
            .chain(scripts_of_the_package(&node.dir, &run))
            .map(of_the_command)
            .collect(),
    };
    let calls = |name: &str| run.split(is_around_a_word).any(|word| word == name);
    if calls("make") || calls("just") {
        for list in LISTS.iter().filter(|list| list.ends_with("file")) {
            texts.add(&node.dir.join(list), |_, _| true);
        }
    }
    texts.follow(&node.dir);
    let inputs = node.spec.inputs.as_deref().unwrap_or_default();
    let is_everything = |input: &String| matches!(input.as_str(), "**" | "**/*" | "." | "*");
    if files.len() <= MOST_INPUTS && !inputs.iter().any(is_everything) {
        for file in files {
            texts.add(&node.dir.join(file), says_what_to_install);
        }
    }
    texts
        .all
        .into_iter()
        .map(|(_, name, text)| (name, text))
        .collect()
}

fn without_their_own_browsers(text: &str) -> String {
    let keeps_its_own = |line: &&str| {
        KEEP_THEIR_OWN_BROWSERS
            .iter()
            .any(|name| line.contains(name))
    };
    let lines = text.lines().filter(|line| !keeps_its_own(line));
    lines.fold(String::new(), |all, line| all + line + "\n")
}

fn programs_named_in(name: &str, text: &str) -> BTreeSet<&'static str> {
    let is_a_list = LISTS.contains(&name) || end_of(name) == "txt";
    let name = if is_a_list { "" } else { name };
    let mut found = programs::programs_in(name, text.as_bytes());
    if BROWSERS.iter().any(|browser| found.contains(browser)) {
        let others = without_their_own_browsers(text);
        let browsers = programs::programs_in(name, others.as_bytes());
        found.retain(|name| !BROWSERS.contains(name) || browsers.contains(name));
    }
    found
}

#[derive(Debug, Default)]
struct Setup {
    texts: Vec<(String, String)>,
    known: Names,
    counted: Names,
}

impl Setup {
    fn of(node: &Node, files: &[String]) -> Self {
        let texts = texts_of(node, files);
        let known = texts
            .iter()
            .flat_map(|(name, text)| programs_named_in(name, text))
            .map(ToOwned::to_owned)
            .collect();
        Self {
            texts,
            known,
            counted: Names::new(),
        }
    }

    fn names(&self, command: &str) -> bool {
        let word = stem(command);
        let lines = self.texts.iter().flat_map(|(_, text)| text.lines());
        lines
            .filter(|line| !line.trim_start().starts_with('#'))
            .any(|line| names_the_word(line, word))
    }
}

#[derive(Debug, Default)]
pub(super) struct Before {
    expected: Names,
    absent: Tools,
}

static MACHINE: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{} {} {} {}",
        std::env::consts::OS,
        sysinfo::System::distribution_id(),
        sysinfo::System::os_version().unwrap_or_default(),
        sysinfo::System::cpu_arch(),
    )
});

impl Before {
    fn turn(&self, found: Tools) -> Tools {
        let turned = found.into_iter().map(|(name, tool)| {
            let tool = self.absent.get(&name).map_or(tool, Arc::clone);
            let is_expected = !tool.is_there && self.expected.contains(&name);
            let tool = if is_expected {
                let machine = &*MACHINE;
                let seen = format!("{name} is installed by a setup task on {machine}\0");
                Arc::new(Tool::to_come(&name, seen.into_bytes()))
            } else {
                tool
            };
            (name, tool)
        });
        turned.collect()
    }
}

#[derive(Debug, Default)]
pub(super) struct Moment {
    before: Option<Before>,
    counted: Option<Tools>,
}

impl Moment {
    pub(super) const fn before(before: Before) -> Self {
        Self {
            before: Some(before),
            counted: None,
        }
    }

    pub(super) const fn counting(before: Option<Before>) -> Self {
        Self {
            before,
            counted: Some(Tools::new()),
        }
    }

    pub(super) fn counted(self) -> Tools {
        self.counted.unwrap_or_default()
    }

    pub(super) fn see(&mut self, found: Tools) -> Tools {
        if let Some(counted) = &mut self.counted {
            let found = found.iter();
            counted.extend(found.map(|(name, tool)| (name.clone(), Arc::clone(tool))));
        }
        match &self.before {
            Some(before) => before.turn(found),
            None => found,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Lead {
    leads_to: String,
    programs: BTreeMap<String, String>,
}

fn digest(tool: &Tool) -> String {
    format!("{:032x}", XxHash3_128::oneshot(&tool.seen))
}

#[derive(Debug, Default)]
pub(super) struct Setups {
    in_front: Vec<BTreeSet<usize>>,
    named: BTreeMap<usize, Setup>,
    starts_every: bool,
    settled: BTreeSet<usize>,
    started: BTreeSet<usize>,
    absent: Tools,
    starts: BTreeMap<usize, String>,
    ends: BTreeMap<usize, String>,
    lacking: BTreeSet<usize>,
}

impl Setups {
    pub(super) fn of(graph: &Graph) -> Self {
        if !graph.nodes.iter().any(|node| node.spec.setup) {
            return Self::default();
        }
        let mut in_front = vec![BTreeSet::new(); graph.nodes.len()];
        for index in graph.levels.iter().flatten() {
            let deps = graph.nodes.get(*index).map_or_default(|node| &*node.deps);
            let mut all = BTreeSet::new();
            for dep in deps {
                all.extend(in_front.get(*dep).into_iter().flatten());
                if graph.nodes.get(*dep).is_some_and(|node| node.spec.setup) {
                    _ = all.insert(*dep);
                }
            }
            if let Some(slot) = in_front.get_mut(*index) {
                *slot = all;
            }
        }
        Self {
            in_front,
            ..Self::default()
        }
    }

    pub(super) fn start_every(self, starts_every: bool) -> Self {
        Self {
            starts_every,
            ..self
        }
    }

    pub(super) fn learn(&mut self, index: usize, node: &Node, files: &[String]) {
        let mut setup = Setup::of(node, files);
        if let Some(known) = self.named.get_mut(&index) {
            setup.counted = std::mem::take(&mut known.counted);
        }
        drop(self.named.insert(index, setup));
    }

    pub(super) fn settle(&mut self, index: usize, is_current: bool) -> bool {
        let is_settled = is_current && !self.starts_every;
        if is_settled {
            _ = self.settled.insert(index);
        } else {
            _ = self.settled.remove(&index);
        }
        is_settled
    }

    fn setups_of(&self, index: usize) -> impl Iterator<Item = (usize, &Setup)> {
        let in_front = self.in_front.get(index).into_iter().flatten().copied();
        in_front
            .chain([index])
            .filter(|setup| !self.settled.contains(setup))
            .filter_map(|setup| Some((setup, self.named.get(&setup)?)))
    }

    fn expected(&self, index: usize, node: &Node) -> Names {
        let mut names = Names::new();
        let mut commands = None;
        for (at, setup) in self.setups_of(index) {
            names.extend(setup.known.iter().cloned());
            if at != index {
                let run = node.spec.run.as_deref().unwrap_or_default();
                let commands = commands.get_or_insert_with(|| commands_in(run));
                let installed = commands.iter().filter(|command| setup.names(command));
                names.extend(installed.cloned());
            }
        }
        names
    }

    pub(super) fn before(&self, index: usize, node: &Node) -> Option<Before> {
        if self.in_front.is_empty() {
            return None;
        }
        let expected = self.expected(index, node);
        let absent = self.absent_before(index);
        let differs = !absent.is_empty()
            || node.deps.iter().any(|dep| self.starts.contains_key(dep))
            || !programs::missing(&expected).is_empty();
        differs.then_some(Before { expected, absent })
    }

    fn absent_before(&self, index: usize) -> Tools {
        let counted = self.setups_of(index).flat_map(|(_, setup)| &setup.counted);
        let names = counted.filter(|name| self.absent.contains_key(*name));
        let names: Names = names.cloned().collect();
        let missing = programs::missing(&names);
        names
            .difference(&missing)
            .filter_map(|name| Some((name.clone(), Arc::clone(self.absent.get(name)?))))
            .collect()
    }

    pub(super) const fn starts(&self) -> &BTreeMap<usize, String> {
        &self.starts
    }

    pub(super) fn start(&self, index: usize) -> Option<&String> {
        self.starts.get(&index)
    }

    pub(super) fn note_start(&mut self, index: usize, key: Option<String>) {
        drop(match key {
            Some(key) => self.starts.insert(index, key),
            None => self.starts.remove(&index),
        });
    }

    pub(super) fn note_end(&mut self, index: usize, key: String) {
        drop(self.ends.insert(index, key));
    }

    pub(super) fn end(&self, index: usize, node: &Node) -> Option<&String> {
        let end = self.ends.get(&index)?;
        (!self.is_missing(index, node)).then_some(end)
    }

    pub(super) fn begin(&mut self, around: &Around, graph: &Graph, index: usize, counted: &Tools) {
        _ = self.started.insert(index);
        let Some(setup) = self.named.get(&index) else {
            return;
        };
        let behind = self.in_front.iter().zip(&graph.nodes);
        let commands = behind
            .filter(|(in_front, _)| in_front.contains(&index))
            .flat_map(|(_, node)| commands_in(node.spec.run.as_deref().unwrap_or_default()))
            .filter(|command| setup.names(command));
        let mut names: Names = setup.known.iter().cloned().chain(commands).collect();
        names.extend(counted.keys().cloned());
        for (name, tool) in programs::look_up(around, &programs::missing(&names)) {
            _ = self.absent.entry(name).or_insert(tool);
        }
        if let Some(setup) = self.named.get_mut(&index) {
            setup.counted = names;
        }
    }

    pub(super) fn note_what_it_lacks(&mut self, index: usize, node: &Node) {
        if self.in_front.is_empty() {
            return;
        }
        let lacks =
            node.deps.iter().any(|dep| self.lacking.contains(dep)) || self.is_missing(index, node);
        if lacks {
            _ = self.lacking.insert(index);
        } else {
            _ = self.lacking.remove(&index);
        }
    }

    fn is_missing(&self, index: usize, node: &Node) -> bool {
        !programs::missing(&self.expected(index, node)).is_empty()
    }

    pub(super) fn tried_in_vain(&self, index: usize, node: &Node) -> bool {
        let started = self
            .setups_of(index)
            .filter(|(at, _)| *at != index && self.started.contains(at));
        let commands = commands_in(node.spec.run.as_deref().unwrap_or_default());
        let named = started.flat_map(|(_, setup)| {
            let commands = commands.iter().filter(|command| setup.names(command));
            setup.known.iter().chain(commands)
        });
        !programs::missing(&named.cloned().collect()).is_empty()
    }

    pub(super) fn lacks_nothing(&mut self, index: usize) {
        _ = self.lacking.remove(&index);
    }

    pub(super) fn lacks(&self, index: usize) -> bool {
        self.lacking.contains(&index)
    }

    fn may_come_from_elsewhere(&self, index: usize, before: &Before) -> bool {
        let in_front = self.in_front.get(index);
        let others = self
            .started
            .iter()
            .filter(|setup| **setup != index)
            .filter(|setup| in_front.is_none_or(|known| !known.contains(setup)))
            .filter_map(|setup| self.named.get(setup));
        others
            .flat_map(|setup| &setup.counted)
            .any(|name| before.absent.contains_key(name))
    }

    pub(super) fn lead(
        &self,
        around: &Around,
        index: usize,
        node: &Node,
        (at_the_end, key): (&Tools, &str),
    ) -> Option<(String, Lead)> {
        let start = self.starts.get(&index)?;
        let before = self.before(index, node)?;
        if self.lacks(index) || self.may_come_from_elsewhere(index, &before) {
            return None;
        }
        let installed = programs::look_up(around, &before.absent.keys().cloned().collect());
        let programs = at_the_end.iter().chain(&installed);
        let programs = programs.filter(|(_, tool)| tool.is_there);
        Some((
            start.clone(),
            Lead {
                leads_to: key.to_owned(),
                programs: programs
                    .map(|(name, tool)| (name.clone(), digest(tool)))
                    .collect(),
            },
        ))
    }
}

pub(super) fn stored_behind(cache: &Cache, around: &Around, start: &str) -> Option<String> {
    let lead = cache.lead(start)?;
    let names = lead.programs.keys().cloned().collect();
    let found = programs::look_up(around, &names);
    let is_another = |(name, tool): (&String, &Arc<Tool>)| {
        tool.is_there && lead.programs.get(name) != Some(&digest(tool))
    };
    if found.iter().any(is_another) {
        return None;
    }
    cache.load(&lead.leads_to).map(|_| lead.leads_to)
}

#[cfg(test)]
mod tests;
