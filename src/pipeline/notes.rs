use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_64;

use super::cache::{Cache, Content};
use super::config::Task;
use super::graph::Node;

const FOLDER: &str = "last-runs";
const SETTINGS: &str = "last-settings";
const MOST_SETTINGS: usize = 20;
const MOST: usize = 3000;
pub(super) const INSIDE: char = '\t';

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Part {
    Settings,
    Task,
    Inputs,
    Upstream,
    Workspace,
    Around,
    Project,
    Names,
    PassedVariables,
    CompilerVariables,
    Variables,
    Secrets,
    Programs,
    Compared,
    Dependencies,
}

impl Part {
    const fn separator(self) -> char {
        match self {
            Self::Settings | Self::Task => INSIDE,
            _ => '/',
        }
    }
}

pub(super) type Digests = BTreeMap<String, u32>;

pub(super) fn digest_of(bytes: &[u8]) -> u32 {
    let [first, second, third, fourth, ..] = XxHash3_64::oneshot(bytes).to_le_bytes();
    u32::from_le_bytes([first, second, third, fourth])
}

pub(super) fn digest_of_a_file(digest: &str) -> u32 {
    let start = digest
        .get(..8)
        .and_then(|start| u32::from_str_radix(start, 16).ok());
    let start = start.unwrap_or_else(|| digest_of(digest.as_bytes()));
    if digest.ends_with("+x") {
        !start
    } else {
        start
    }
}

const fn too_short_to_guess(digest: u32) -> u32 {
    digest & 0xffff
}

pub(super) fn add_settings(found: &mut Digests, name: String, text: &str) {
    if let Ok(table) = text.parse::<toml::Table>() {
        for (setting, value) in &table {
            add_setting(found, format!("{name}{INSIDE}{setting}"), value);
        }
    }
    _ = found.insert(name, digest_of(text.as_bytes()));
}

fn add_setting(found: &mut Digests, name: String, value: &toml::Value) {
    match value {
        toml::Value::Table(table) if !table.is_empty() => {
            for (setting, value) in table {
                add_setting(found, format!("{name}{INSIDE}{setting}"), value);
            }
        }
        value => {
            _ = found.insert(name, digest_of(value.to_string().as_bytes()));
        }
    }
}

fn may_hold_secrets(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.starts_with(".env")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    Key,
    Notes,
    Both,
}

#[derive(Debug)]
pub(super) struct Notes {
    want: Want,
    parts: BTreeMap<Part, Digests>,
}

impl Notes {
    pub(super) const fn new(want: Want) -> Self {
        Self {
            want,
            parts: BTreeMap::new(),
        }
    }

    pub(super) const fn none() -> Self {
        Self::new(Want::Key)
    }

    pub(super) fn are_wanted(&self) -> bool {
        self.want != Want::Key
    }

    pub(super) fn are_all(&self) -> bool {
        self.want == Want::Notes
    }

    pub(super) fn add(&mut self, part: Part, name: impl Into<String>, digest: u32) {
        if self.are_wanted() {
            let digests = self.parts.entry(part).or_default();
            _ = digests.insert(name.into(), digest);
        }
    }

    pub(super) fn text(&mut self, part: Part, name: &str, text: &str) {
        if self.are_wanted() {
            self.add(part, name, digest_of(text.as_bytes()));
        }
    }

    pub(super) fn variable(&mut self, part: Part, name: &str, value: &[u8]) {
        if self.are_wanted() {
            self.add(part, name, too_short_to_guess(digest_of(value)));
        }
    }

    pub(super) fn task(&mut self, task: &Task) {
        let spec = serde_json::to_value(task).unwrap_or_default();
        for (name, value) in spec.as_object().into_iter().flatten() {
            self.text(Part::Task, name, &value.to_string());
        }
    }

    pub(super) fn program(&mut self, name: &str, seen: &[u8]) {
        if self.are_wanted() && !seen.is_empty() {
            self.add(Part::Programs, name, digest_of(seen));
        }
    }

    pub(super) fn secret(&mut self, name: &str, value: &str, salt: &str) {
        if self.are_wanted() {
            let salted = format!("{salt}\0{value}");
            self.variable(Part::Secrets, name, salted.as_bytes());
        }
    }

    pub(super) fn file(&mut self, part: Part, name: String, digest: u32) {
        let digest = if may_hold_secrets(&name) {
            too_short_to_guess(digest)
        } else {
            digest
        };
        self.add(part, name, digest);
    }

    pub(super) fn file_at(&mut self, part: Part, path: &Path, name: impl FnOnce() -> String) {
        if self.are_wanted()
            && let Ok(digest) = super::cache::digest(path)
        {
            self.file(part, name(), digest_of_a_file(&digest));
        }
    }

    pub(super) fn files(&mut self, part: Part, files: &[(String, PathBuf)]) {
        for (name, path) in files {
            self.file_at(part, path, || name.clone());
        }
    }

    pub(super) fn content(&mut self, part: Part, folder: &str, content: &Content) {
        if !self.are_wanted() {
            return;
        }
        for (name, digest) in content.files.iter().zip(&content.digests) {
            if let Some(digest) = digest {
                let name = match folder {
                    "" | "." => name.clone(),
                    _ => format!("{folder}/{name}"),
                };
                self.file(part, name, *digest);
            }
        }
    }

    pub(super) fn of(&self, part: Part) -> Option<&Digests> {
        self.parts.get(&part)
    }
}

fn start_of(name: &str, separator: char, depth: usize) -> &str {
    let Some(last) = depth.checked_sub(1) else {
        return "";
    };
    let end = name.match_indices(separator).nth(last);
    end.and_then(|(at, _)| name.get(..=at)).unwrap_or(name)
}

fn in_folders(digests: &Digests, separator: char, depth: usize) -> Digests {
    let mut all = Digests::new();
    for (name, digest) in digests {
        let start = start_of(name, separator, depth);
        if start == name {
            _ = all.insert(name.clone(), *digest);
            continue;
        }
        let before = all.get(start).copied().unwrap_or_default();
        let mut bytes = before.to_le_bytes().to_vec();
        bytes.extend(name.as_bytes());
        bytes.extend(digest.to_le_bytes());
        _ = all.insert(start.to_owned(), digest_of(&bytes));
    }
    all
}

fn deepest_that_fits(digests: &Digests, separator: char) -> usize {
    const DEEPEST: usize = 16;
    let fits = |depth: &usize| {
        let mut count = 0;
        let mut last = None;
        for name in digests.keys() {
            let start = start_of(name, separator, *depth);
            if last != Some(start) {
                count += 1;
                last = Some(start);
            }
        }
        count <= MOST
    };
    (1..=DEEPEST).take_while(fits).last().unwrap_or(0)
}

#[derive(Debug, Serialize, Deserialize)]
struct Listed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<usize>,
    digests: Digests,
}

impl Listed {
    fn new(part: Part, digests: &Digests) -> Self {
        if digests.len() <= MOST {
            return Self {
                depth: None,
                digests: digests.clone(),
            };
        }
        let depth = deepest_that_fits(digests, part.separator());
        Self {
            depth: Some(depth),
            digests: in_folders(digests, part.separator(), depth),
        }
    }

    fn differences(&self, part: Part, now: &Digests) -> Vec<Difference> {
        let grouped = self
            .depth
            .map(|depth| in_folders(now, part.separator(), depth));
        between(part, &self.digests, grouped.as_ref().unwrap_or(now))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum End {
    Kept,
    Failed,
    FilesChanged,
    NotKept,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct LastRun {
    pub(super) rasp: String,
    pub(super) key: String,
    pub(super) end: End,
    settings: String,
    parts: BTreeMap<Part, Listed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Changed,
    New,
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Difference {
    pub(super) part: Part,
    pub(super) name: String,
    pub(super) change: Change,
}

fn short(bytes: &[u8]) -> String {
    format!("{:016x}", XxHash3_64::oneshot(bytes))
}

fn file(cache: &Cache, node: &Node) -> PathBuf {
    cache.dir.join(FOLDER).join(short(node.id.as_bytes()))
}

impl LastRun {
    pub(super) fn is_there(cache: &Cache, node: &Node) -> bool {
        file(cache, node).is_file()
    }

    pub(super) fn load(cache: &Cache, node: &Node) -> Option<Self> {
        let text = crate::cache::read_shared(&file(cache, node)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub(super) fn new(key: String, settings: String, notes: &Notes, end: End) -> Self {
        Self {
            rasp: env!("CARGO_PKG_VERSION").to_owned(),
            key,
            end,
            settings,
            parts: notes
                .parts
                .iter()
                .map(|(part, digests)| (*part, Listed::new(*part, digests)))
                .collect(),
        }
    }

    pub(super) fn keep(&self, cache: &Cache, node: &Node) -> anyhow::Result<()> {
        cache.prepare()?;
        let path = file(cache, node);
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)?;
        crate::cache::write_shared(dir, &path, &serde_json::to_vec(self)?).map(drop)
    }

    pub(super) fn differences(&self, notes: &Notes) -> Vec<Difference> {
        let none = Digests::new();
        let mut parts: Vec<Part> = self.parts.keys().copied().collect();
        parts.extend(notes.parts.keys());
        parts.sort_unstable();
        parts.dedup();
        let of_one = |part: Part| {
            let now = notes.of(part).unwrap_or(&none);
            self.parts.get(&part).map_or_else(
                || between(part, &none, now),
                |listed| listed.differences(part, now),
            )
        };
        parts.into_iter().flat_map(of_one).collect()
    }

    pub(super) fn differences_of_settings(
        &self,
        cache: &Cache,
        id: &str,
        now: impl FnOnce() -> Digests,
    ) -> Vec<Difference> {
        if self.settings == id {
            return Vec::new();
        }
        let path = cache.dir.join(SETTINGS).join(&self.settings);
        let before = crate::cache::read_shared(&path).ok();
        let before = before.and_then(|text| serde_json::from_str::<Listed>(&text).ok());
        before.map_or_else(
            || {
                vec![Difference {
                    part: Part::Settings,
                    name: String::new(),
                    change: Change::Changed,
                }]
            },
            |before| before.differences(Part::Settings, &now()),
        )
    }
}

pub(super) fn inside_the_task(task: &str) -> String {
    format!("{INSIDE}tasks{INSIDE}{task}{INSIDE}")
}

pub(super) fn file_of_the_task<'a>(settings: &'a Digests, task: &str) -> Option<&'a str> {
    let inside = inside_the_task(task);
    let file = |name: &'a String| name.split_once(&inside).map(|(file, _)| file);
    settings.keys().find_map(file)
}

pub(super) fn id_of_settings(text: &str) -> String {
    short(text.as_bytes())
}

pub(super) fn keep_settings(cache: &Cache, id: &str, settings: &Digests) -> anyhow::Result<()> {
    let dir = cache.dir.join(SETTINGS);
    let path = dir.join(id);
    if settings.is_empty() || path.is_file() {
        return Ok(());
    }
    cache.prepare()?;
    std::fs::create_dir_all(&dir)?;
    let listed = Listed::new(Part::Settings, settings);
    _ = crate::cache::write_shared(&dir, &path, &serde_json::to_vec(&listed)?)?;
    let mut kept: Vec<_> = std::fs::read_dir(&dir)?
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    kept.sort_unstable();
    let surplus = kept.len().saturating_sub(MOST_SETTINGS);
    let old = kept.iter().take(surplus).map(|(_, old)| old);
    for old in old.filter(|old| **old != path) {
        drop(std::fs::remove_file(old));
    }
    Ok(())
}

fn between(part: Part, before: &Digests, now: &Digests) -> Vec<Difference> {
    let found = |name: &String, change| Difference {
        part,
        name: name.clone(),
        change,
    };
    let here = now
        .iter()
        .filter_map(|(name, digest)| match before.get(name) {
            Some(known) if known == digest => None,
            Some(_) => Some(found(name, Change::Changed)),
            None => Some(found(name, Change::New)),
        });
    let gone = before.keys().filter(|name| !now.contains_key(*name));
    let mut all: Vec<Difference> = here
        .chain(gone.map(|name| found(name, Change::Gone)))
        .collect();
    all.sort_by(|left, right| left.name.cmp(&right.name));
    all
}

#[cfg(test)]
mod tests {
    use super::{
        Cache, Change, Digests, End, LastRun, Listed, MOST, MOST_SETTINGS, Notes, Part, SETTINGS,
        Want, add_settings, digest_of, digest_of_a_file, id_of_settings, keep_settings,
    };

    fn many(count: usize) -> Digests {
        let name = |at: usize| format!("src/part{}/file{at}.ts", at % 50);
        (0..count)
            .map(|at| (name(at), digest_of(&at.to_le_bytes())))
            .collect()
    }

    fn notes(digests: &Digests) -> Notes {
        let mut notes = Notes::new(Want::Both);
        for (name, digest) in digests {
            notes.file(Part::Inputs, name.clone(), *digest);
        }
        notes
    }

    fn changes(before: &Digests, now: &Digests) -> Vec<(String, Change)> {
        let last = LastRun::new(String::new(), String::new(), &notes(before), End::Kept);
        let text = serde_json::to_string(&last).unwrap();
        let last: LastRun = serde_json::from_str(&text).unwrap();
        let found = last.differences(&notes(now)).into_iter();
        found.map(|found| (found.name, found.change)).collect()
    }

    #[test]
    fn every_file_of_a_small_list_is_named() {
        let before = many(20);
        assert_eq!(changes(&before, &before), []);
        let mut now = before.clone();
        _ = now.remove("src/part3/file3.ts");
        _ = now.insert("src/part4/file4.ts".to_owned(), 1);
        _ = now.insert("src/part5/new.ts".to_owned(), 1);
        assert_eq!(
            changes(&before, &now),
            [
                ("src/part3/file3.ts".to_owned(), Change::Gone),
                ("src/part4/file4.ts".to_owned(), Change::Changed),
                ("src/part5/new.ts".to_owned(), Change::New),
            ]
        );
    }

    #[test]
    fn a_long_list_is_kept_by_folder_and_stays_small() {
        let before = many(MOST * 3);
        let listed = Listed::new(Part::Inputs, &before);
        assert_eq!((listed.depth, listed.digests.len()), (Some(2), 50));
        assert_eq!(changes(&before, &before), []);
        let mut now = before.clone();
        _ = now.insert("src/part7/file7.ts".to_owned(), 1);
        let folder = vec![("src/part7/".to_owned(), Change::Changed)];
        assert_eq!(changes(&before, &now), folder);
        let flat: Digests = (0..=MOST).map(|at| (format!("{at}.txt"), 1)).collect();
        let listed = Listed::new(Part::Inputs, &flat);
        assert_eq!((listed.depth, listed.digests.len()), (Some(0), 1));
        let mut now = flat.clone();
        _ = now.remove("7.txt");
        assert_eq!(changes(&flat, &now), [(String::new(), Change::Changed)]);
    }

    #[test]
    fn a_file_that_may_be_run_now_has_another_digest() {
        let digest = "0123456789abcdef";
        assert_eq!(digest_of_a_file(digest), 0x0123_4567);
        assert_ne!(
            digest_of_a_file(digest),
            digest_of_a_file(&format!("{digest}+x"))
        );
    }

    #[test]
    fn what_may_be_a_secret_is_kept_too_short_to_be_guessed() {
        let mut notes = Notes::new(Want::Both);
        notes.variable(Part::Variables, "TOKEN", b"hunter2");
        notes.secret("KEY", "hunter2", "salt");
        notes.file(Part::Inputs, "app/.env.local".to_owned(), u32::MAX);
        notes.file(Part::Inputs, "app/env.ts".to_owned(), u32::MAX);
        let of = |part, name: &str| notes.of(part).unwrap()[name];
        assert!(of(Part::Variables, "TOKEN") <= 0xffff);
        assert!(of(Part::Secrets, "KEY") <= 0xffff);
        assert_ne!(of(Part::Secrets, "KEY"), of(Part::Variables, "TOKEN"));
        assert_eq!(of(Part::Inputs, "app/.env.local"), 0xffff);
        assert_eq!(of(Part::Inputs, "app/env.ts"), u32::MAX);
    }

    #[test]
    fn settings_are_kept_once_and_only_the_latest() {
        let project = tempfile::tempdir().unwrap();
        let cache = Cache::new(project.path());
        let settings = |run: &str| {
            let text = format!("[tasks.tea]\nrun = \"{run}\"\n");
            let mut found = Digests::new();
            add_settings(&mut found, "rasp.toml".to_owned(), &text);
            (id_of_settings(&text), found)
        };
        let last =
            |run: &str| LastRun::new(String::new(), settings(run).0, &notes(&many(1)), End::Kept);
        let names = |run: &str| -> Vec<String> {
            let (id, now) = settings("now");
            let found = last(run).differences_of_settings(&cache, &id, || now);
            found.into_iter().map(|found| found.name).collect()
        };
        let keep = |run: &str| {
            let (id, found) = settings(run);
            keep_settings(&cache, &id, &found).unwrap();
        };
        let folder = cache.dir.join(SETTINGS);
        let count = || std::fs::read_dir(&folder).unwrap().count();
        keep("first");
        keep("first");
        assert_eq!(count(), 1);
        assert_eq!(names("now"), [""; 0]);
        assert_eq!(names("first"), ["rasp.toml", "rasp.toml\ttasks\ttea\trun"]);
        for at in 0..MOST_SETTINGS * 2 {
            keep(&at.to_string());
            assert!(folder.join(settings(&at.to_string()).0).is_file());
        }
        assert_eq!(count(), MOST_SETTINGS);
        for entry in std::fs::read_dir(&folder).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        assert_eq!(names("first"), [""]);
    }

    #[test]
    fn nothing_is_noted_unless_it_is_wanted() {
        let mut notes = Notes::none();
        notes.text(Part::Task, "run", "true");
        assert!(!notes.are_wanted() && notes.of(Part::Task).is_none());
    }
}
