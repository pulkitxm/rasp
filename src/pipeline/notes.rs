use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use etcetera::BaseStrategy as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use twox_hash::XxHash3_64;

use super::cache::{Cache, Content};
use super::config::Task;
use super::graph::Node;

const FOLDER: &str = "last-runs";
const LISTS: &str = "last-lists";
const KEY: &str = "last-runs.key";
const TIDIED: &str = ".tidied";
const TIDY_EVERY: Duration = Duration::from_hours(24);
const KEEP_NEW: Duration = Duration::from_hours(1);
const MOST: usize = 3000;
const LONGEST_HASH: usize = 128;
const SPARE_LISTS: usize = 64;
const RESULTS: &str = "runs";
pub(super) const INSIDE: char = '\t';

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Part {
    Settings,
    Task,
    Inputs,
    Upstream,
    Far,
    Named,
    Workspace,
    Around,
    Project,
    Names,
    Targets,
    PassedVariables,
    CompilerVariables,
    Variables,
    Secrets,
    Programs,
    Compared,
    Dependencies,
    Called,
}

impl Part {
    const fn separator(self) -> char {
        match self {
            Self::Settings | Self::Task => INSIDE,
            _ => '/',
        }
    }

    pub(super) const fn is_of_variables(self) -> bool {
        matches!(
            self,
            Self::PassedVariables | Self::CompilerVariables | Self::Variables | Self::Secrets
        )
    }

    const fn is_whole(self) -> bool {
        matches!(self, Self::Upstream | Self::Far)
    }

    pub(super) const fn is_of_files(self) -> bool {
        matches!(
            self,
            Self::Inputs
                | Self::Upstream
                | Self::Far
                | Self::Named
                | Self::Workspace
                | Self::Around
                | Self::Project
                | Self::Names
                | Self::Called
        )
    }
}

pub(super) type Digests = BTreeMap<String, u64>;

fn mixed(bytes: &[u8]) -> u64 {
    XxHash3_64::oneshot(bytes)
}

pub(super) fn digest_of_a_file(digest: &str) -> u128 {
    let start = digest
        .get(..32)
        .and_then(|start| u128::from_str_radix(start, 16).ok());
    let start = start.unwrap_or_else(|| u128::from(mixed(digest.as_bytes())));
    if digest.ends_with("+x") {
        !start
    } else {
        start
    }
}

pub(super) fn id_of_texts(texts: &Texts) -> String {
    let mut hasher = Sha256::new();
    for part in texts.iter().flat_map(|(name, text)| [name, text]) {
        hasher.update(part.len().to_le_bytes());
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let start = digest.first_chunk().copied();
    format!("settings {:032x}", start.map_or(0, u128::from_le_bytes))
}

#[derive(Debug)]
pub(super) struct Seal {
    hasher: Sha256,
    mark: String,
}

fn real(path: &Path) -> PathBuf {
    let mut folders = path.ancestors();
    let found = folders.find_map(|folder| {
        let rest = path.strip_prefix(folder).ok()?;
        Some(dunce::canonicalize(folder).ok()?.join(rest))
    });
    found.unwrap_or_else(|| path.to_path_buf())
}

fn place_of_the_key(root: &Path) -> Option<PathBuf> {
    let base = etcetera::choose_base_strategy().ok()?;
    let dir = base.state_dir().unwrap_or_else(|| base.cache_dir());
    let path = dir.join("rasp").join(KEY);
    (path.is_absolute() && !real(&path).starts_with(real(root))).then_some(path)
}

impl Seal {
    fn of(key: &str) -> Option<Self> {
        const LENGTH: usize = 64;
        const FEWEST_DIGITS: usize = 8;
        let key = key.trim();
        let digits: BTreeSet<u8> = key.bytes().collect();
        let is_a_key = key.len() == LENGTH
            && digits.len() >= FEWEST_DIGITS
            && digits.iter().all(u8::is_ascii_hexdigit);
        is_a_key.then(|| {
            let hasher = Sha256::new_with_prefix(key);
            let mut of_the_mark = hasher.clone();
            of_the_mark.update("\0mark");
            Self {
                hasher,
                mark: short(&of_the_mark.finalize()),
            }
        })
    }

    fn read(path: &Path) -> Option<Self> {
        Self::of(&std::fs::read_to_string(path).ok()?)
    }

    fn make(path: &Path) -> Option<Self> {
        use std::io::Write as _;
        let dir = path.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        let mut file = tempfile::NamedTempFile::new_in(dir).ok()?;
        file.write_all(super::cache::new_salt().as_bytes()).ok()?;
        if Self::read(path).is_none() && path.symlink_metadata().is_ok() {
            drop(file.persist(path));
        } else {
            drop(file.persist_noclobber(path));
        }
        Self::read(path)
    }

    fn digest(&self, name: &str, bytes: &[u8]) -> u64 {
        let mut hasher = self.hasher.clone();
        for part in [name.as_bytes(), bytes] {
            hasher.update(part.len().to_le_bytes());
            hasher.update(part);
        }
        let digest = hasher.finalize();
        digest.first_chunk().copied().map_or(0, u64::from_le_bytes)
    }
}

#[derive(Debug, Clone)]
pub(super) enum Source {
    Content(Arc<Content>),
    Read(Arc<[(String, String)]>),
    Names(Arc<[String]>),
    Settings(Arc<Texts>),
}

pub(super) type Texts = Vec<(String, String)>;

impl Source {
    fn digests(&self, seal: Option<&Seal>) -> Digests {
        let sealed = |name: &str, bytes: &[u8]| seal.map_or(0, |seal| seal.digest(name, bytes));
        match self {
            Self::Content(content) => {
                let digests = content.files.iter().zip(&content.digests);
                digests
                    .filter_map(|(name, digest)| {
                        let digest = (*digest)?;
                        Some((name.clone(), sealed(name, &digest.to_le_bytes())))
                    })
                    .collect()
            }
            Self::Read(read) => read
                .iter()
                .map(|(name, digest)| {
                    let digest = digest_of_a_file(digest);
                    (name.clone(), sealed(name, &digest.to_le_bytes()))
                })
                .collect(),
            Self::Names(names) => names.iter().map(|name| (name.clone(), 0)).collect(),
            Self::Settings(texts) => {
                let mut found = BTreeMap::new();
                for (name, text) in &**texts {
                    add_settings(&mut found, name.clone(), text);
                }
                found
                    .into_iter()
                    .map(|(name, text)| {
                        let digest = sealed(&name, text.as_bytes());
                        (name, digest)
                    })
                    .collect()
            }
        }
    }

    const fn separator(&self) -> char {
        match self {
            Self::Settings(_) => INSIDE,
            _ => '/',
        }
    }
}

pub(super) type Settings = BTreeMap<String, String>;

pub(super) fn add_settings(found: &mut Settings, name: String, text: &str) {
    if let Ok(table) = text.parse::<toml::Table>() {
        for (setting, value) in &table {
            add_setting(found, format!("{name}{INSIDE}{setting}"), value);
        }
    }
    drop(found.insert(name, text.to_owned()));
}

fn add_setting(found: &mut Settings, name: String, value: &toml::Value) {
    match value {
        toml::Value::Table(table) if !table.is_empty() => {
            for (setting, value) in table {
                add_setting(found, format!("{name}{INSIDE}{setting}"), value);
            }
        }
        value => drop(found.insert(name, value.to_string())),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    Key,
    Notes,
    Both,
}

#[derive(Debug, Clone)]
struct List {
    hash: String,
    source: Source,
}

#[derive(Debug)]
pub(super) struct Notes {
    want: Want,
    at: u64,
    seal: Option<Arc<Seal>>,
    parts: BTreeMap<Part, Digests>,
    lists: BTreeMap<(Part, String), List>,
    namers: BTreeMap<String, String>,
}

impl Notes {
    const fn new(want: Want, at: u64, seal: Option<Arc<Seal>>) -> Self {
        Self {
            want,
            at,
            seal,
            parts: BTreeMap::new(),
            lists: BTreeMap::new(),
            namers: BTreeMap::new(),
        }
    }

    pub(super) const fn none() -> Self {
        Self::new(Want::Key, 0, None)
    }

    pub(super) fn are_wanted(&self) -> bool {
        self.want != Want::Key
    }

    pub(super) fn are_all(&self) -> bool {
        self.want == Want::Notes
    }

    pub(super) fn add(&mut self, part: Part, name: &str, bytes: &[u8]) {
        if !self.are_wanted() {
            return;
        }
        let digest = self
            .seal
            .as_ref()
            .map_or(0, |seal| seal.digest(name, bytes));
        let digests = self.parts.entry(part).or_default();
        _ = digests
            .entry(name.to_owned())
            .and_modify(|known| {
                if *known != digest {
                    *known = known.rotate_left(1) ^ digest;
                }
            })
            .or_insert(digest);
    }

    pub(super) fn without(&mut self, part: Part, name: &str) {
        if let Some(digests) = self.parts.get_mut(&part) {
            _ = digests.remove(name);
        }
    }

    pub(super) fn task(&mut self, task: &Task) {
        let spec = serde_json::to_value(task).unwrap_or_default();
        for (name, value) in spec.as_object().into_iter().flatten() {
            self.add(Part::Task, name, value.to_string().as_bytes());
        }
    }

    pub(super) fn program(&mut self, name: &str, seen: &[u8]) {
        if !seen.is_empty() {
            self.add(Part::Programs, name, seen);
        }
    }

    pub(super) fn file_at(&mut self, part: Part, path: &Path, name: impl FnOnce() -> String) {
        if self.are_wanted()
            && let Ok(digest) = super::cache::digest(path)
        {
            self.add(part, &name(), digest.as_bytes());
        }
    }

    pub(super) fn target(&mut self, root: &Path, path: &Path, is_there: bool) {
        if self.are_wanted() {
            let name = super::place_of(root, path);
            self.add(Part::Targets, &name, &[u8::from(is_there)]);
        }
    }

    pub(super) fn files(&mut self, part: Part, root: &Path, files: &[(String, PathBuf)]) {
        for (name, path) in files {
            self.file_at(part, path, || {
                if name.starts_with("~/") {
                    name.clone()
                } else {
                    super::place_of(root, path)
                }
            });
        }
    }

    pub(super) fn list(&mut self, part: Part, folder: String, hash: &str, source: Source) {
        debug_assert!(hash.len() <= LONGEST_HASH, "each task hashes this again");
        if self.are_wanted() {
            let hash = hash.to_owned();
            drop(self.lists.insert((part, folder), List { hash, source }));
        }
    }

    pub(super) fn content(&mut self, part: Part, folder: String, content: &Arc<Content>) {
        if part.is_whole() || !content.files.is_empty() {
            let source = Source::Content(Arc::clone(content));
            self.list(part, folder, &content.hash, source);
        }
    }

    pub(super) fn named_by(&mut self, name: String, manifest: String) {
        if self.are_wanted() {
            drop(self.namers.insert(name, manifest));
        }
    }

    pub(super) fn namer_of(&self, name: &str) -> Option<&str> {
        self.namers.get(name).map(String::as_str)
    }

    pub(super) fn of(&self, part: Part) -> Option<&Digests> {
        self.parts.get(&part)
    }

    pub(super) fn contents(&self) -> impl Iterator<Item = (&str, &Arc<Content>)> {
        let lists = self.lists.iter();
        lists.filter_map(|((part, folder), list)| match (part, &list.source) {
            (Part::Inputs | Part::Upstream | Part::Far, Source::Content(content)) => {
                Some((folder.as_str(), content))
            }
            _ => None,
        })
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
        _ = all.insert(start.to_owned(), mixed(&bytes));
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
    fn new(digests: &Digests, separator: char) -> Self {
        if digests.len() <= MOST {
            return Self {
                depth: None,
                digests: digests.clone(),
            };
        }
        let depth = deepest_that_fits(digests, separator);
        Self {
            depth: Some(depth),
            digests: in_folders(digests, separator, depth),
        }
    }

    fn changes(&self, now: &Digests, separator: char, sees: Sees) -> Vec<(String, Change)> {
        let Some(depth) = self.depth else {
            return between(&self.digests, now, sees);
        };
        if sees == Sees::Names {
            return Vec::new();
        }
        between(&self.digests, &in_folders(now, separator, depth), sees)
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
    id: String,
    task: String,
    folder: String,
    #[serde(skip)]
    pub(super) key: String,
    pub(super) end: End,
    at: u64,
    mark: String,
    parts: BTreeMap<Part, Digests>,
    lists: BTreeMap<Part, BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Changed,
    New,
    Gone,
    Counted,
    LeftOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sees {
    Names,
    Contents,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Difference {
    pub(super) part: Part,
    pub(super) folder: String,
    pub(super) name: String,
    pub(super) change: Change,
}

fn short(bytes: &[u8]) -> String {
    format!("{:016x}", mixed(bytes))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

fn between(before: &Digests, now: &Digests, sees: Sees) -> Vec<(String, Change)> {
    let here = now
        .iter()
        .filter_map(|(name, digest)| match before.get(name) {
            Some(known) if known == digest || sees == Sees::Names => None,
            Some(_) => Some((name.clone(), Change::Changed)),
            None => Some((name.clone(), Change::New)),
        });
    let gone = before.keys().filter(|name| !now.contains_key(*name));
    let mut all: Vec<_> = here
        .chain(gone.map(|name| (name.clone(), Change::Gone)))
        .collect();
    all.sort_by(|left, right| left.0.cmp(&right.0));
    all
}

#[derive(Debug, Default)]
struct Seen {
    now: HashMap<String, Arc<Digests>>,
    before: HashMap<String, Arc<Listed>>,
    written: BTreeSet<String>,
}

#[derive(Debug)]
pub(super) struct Store {
    root: PathBuf,
    dir: PathBuf,
    seal: OnceLock<Option<Arc<Seal>>>,
    seen: Mutex<Seen>,
    cannot_write: OnceLock<()>,
}

#[derive(Debug, Default)]
pub(super) struct Differences {
    pub(super) found: Vec<Difference>,
    pub(super) sees_only_names: bool,
    pub(super) had_no_key: bool,
}

impl Store {
    pub(super) fn new(cache: &Cache, root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            dir: cache.dir.clone(),
            seal: OnceLock::new(),
            seen: Mutex::default(),
            cannot_write: OnceLock::new(),
        }
    }

    #[cfg(test)]
    fn sealed_with(cache: &Cache, key: &str) -> Self {
        let store = Self::new(cache, Path::new(""));
        store
            .seal
            .set(Seal::of(&short(key.as_bytes()).repeat(4)).map(Arc::new))
            .unwrap();
        store
    }

    fn seal(&self, may_make: bool) -> Option<Arc<Seal>> {
        let found = self.seal.get_or_init(|| {
            let path = place_of_the_key(&self.root)?;
            let seal = Seal::read(&path).or_else(|| may_make.then(|| Seal::make(&path)).flatten());
            seal.map(Arc::new)
        });
        found.clone()
    }

    pub(super) fn notes_to_compare(&self, want: Want) -> Notes {
        Notes::new(want, now(), self.seal(false))
    }

    pub(super) fn notes_to_keep(&self, want: Want) -> Notes {
        Notes::new(want, now(), self.seal(true))
    }

    fn seen<T>(&self, look: impl FnOnce(&mut Seen) -> T) -> T {
        look(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(FOLDER).join(short(id.as_bytes()))
    }

    pub(super) fn has(&self, node: &Node) -> bool {
        self.file(&node.id).is_file()
    }

    pub(super) fn has_results(&self) -> bool {
        std::fs::read_dir(self.dir.join(RESULTS)).is_ok_and(|mut found| found.next().is_some())
    }

    pub(super) fn has_to_learn(&self, node: &Node, key: &str) -> bool {
        self.cannot_write.get().is_none() && !self.is_last(node, key)
    }

    fn is_last(&self, node: &Node, key: &str) -> bool {
        use std::io::{BufRead as _, Read as _};
        let Ok(file) = std::fs::File::open(self.file(&node.id)) else {
            return false;
        };
        let size = file.metadata().map_or(0, |found| found.len());
        let mut start = String::new();
        let mut file = std::io::BufReader::with_capacity(128, file.take(128));
        file.read_line(&mut start).is_ok()
            && size
                .checked_sub(u64::try_from(start.len()).unwrap_or(u64::MAX))
                .is_some_and(|rest| start == first_line(key, rest))
    }

    pub(super) fn load(&self, node: &Node) -> Option<LastRun> {
        read_last(&self.file(&node.id)).filter(|last| last.id == node.id)
    }

    fn id_of(&self, list: &List, seal: Option<&Seal>) -> String {
        seal.map_or_else(
            || {
                let digests = self.digests(list, None);
                let names: Vec<&str> = digests.keys().map(String::as_str).collect();
                short(names.join("\n").as_bytes())
            },
            |seal| format!("{:016x}", seal.digest("list", list.hash.as_bytes())),
        )
    }

    fn digests(&self, list: &List, seal: Option<&Seal>) -> Arc<Digests> {
        const MOST_LISTS: usize = 1000;
        if let Some(known) = self.seen(|seen| seen.now.get(&list.hash).map(Arc::clone)) {
            return known;
        }
        let found = Arc::new(list.source.digests(seal));
        self.seen(|seen| {
            if seen.now.len() > MOST_LISTS {
                seen.now.clear();
            }
            drop(seen.now.insert(list.hash.clone(), Arc::clone(&found)));
        });
        found
    }

    fn before(&self, id: &str) -> Option<Arc<Listed>> {
        if let Some(known) = self.seen(|seen| seen.before.get(id).cloned()) {
            return Some(known);
        }
        let is_an_id = id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
        let found = is_an_id
            .then(|| crate::cache::read_shared(&self.dir.join(LISTS).join(id)).ok())
            .flatten()
            .and_then(|text| serde_json::from_str(&text).ok())
            .map(Arc::new);
        if let Some(found) = &found {
            let found = Arc::clone(found);
            drop(self.seen(|seen| seen.before.insert(id.to_owned(), found)));
        }
        found
    }

    fn keep_list(&self, id: &str, list: &List, seal: Option<&Seal>) -> anyhow::Result<()> {
        if self.seen(|seen| seen.written.contains(id)) {
            return Ok(());
        }
        let dir = self.dir.join(LISTS);
        let path = dir.join(id);
        let is_kept = crate::cache::read_shared(&path)
            .is_ok_and(|text| serde_json::from_str::<Listed>(&text).is_ok());
        if !is_kept {
            let listed = Listed::new(&self.digests(list, seal), list.source.separator());
            std::fs::create_dir_all(&dir)?;
            _ = crate::cache::write_shared(&dir, &path, &serde_json::to_vec(&listed)?)?;
        }
        _ = self.seen(|seen| seen.written.insert(id.to_owned()));
        Ok(())
    }

    pub(super) fn keep(&self, node: &Node, folder: String, key: &str, end: End, notes: &Notes) {
        if self.cannot_write.get().is_none()
            && self.try_to_keep(node, folder, key, end, notes).is_err()
        {
            _ = self.cannot_write.set(());
        }
    }

    fn try_to_keep(
        &self,
        node: &Node,
        folder: String,
        key: &str,
        end: End,
        notes: &Notes,
    ) -> anyhow::Result<()> {
        let seal = notes.seal.as_deref();
        let mut last = LastRun {
            rasp: env!("CARGO_PKG_VERSION").to_owned(),
            id: node.id.clone(),
            task: node.task.clone(),
            folder,
            key: key.to_owned(),
            end,
            at: notes.at,
            mark: seal.map_or_default(|seal| seal.mark.clone()),
            parts: notes.parts.clone(),
            lists: BTreeMap::new(),
        };
        Cache {
            dir: self.dir.clone(),
        }
        .prepare()?;
        for ((part, folder), list) in &notes.lists {
            let id = self.id_of(list, seal);
            self.keep_list(&id, list, seal)?;
            let lists = last.lists.entry(*part).or_default();
            drop(lists.insert(folder.clone(), id));
        }
        let path = self.file(&node.id);
        let dir = self.dir.join(FOLDER);
        std::fs::create_dir_all(&dir)?;
        let text = serde_json::to_string(&last)?;
        let length = u64::try_from(text.len())?;
        let text = first_line(key, length) + &text;
        crate::cache::write_shared(&dir, &path, text.as_bytes()).map(drop)
    }

    pub(super) fn differences(&self, last: &LastRun, notes: &Notes) -> Differences {
        let seal = notes.seal.as_deref();
        let is_sealed_alike = seal.is_some_and(|seal| seal.mark == last.mark);
        let sees = if is_sealed_alike {
            Sees::Contents
        } else {
            Sees::Names
        };
        let mut all = Vec::new();
        let none = Digests::new();
        let parts: BTreeSet<&Part> = last.parts.keys().chain(notes.parts.keys()).collect();
        for part in parts {
            let before = last.parts.get(part).unwrap_or(&none);
            let mut changes = between(before, notes.of(*part).unwrap_or(&none), sees);
            if part.is_of_variables() {
                changes.retain_mut(|(name, change)| {
                    if *change == Change::Changed {
                        return true;
                    }
                    let ends = [&last.parts, &notes.parts].map(|parts| variable_in(parts, name));
                    let [Some(before), Some(now)] = ends else {
                        return true;
                    };
                    *change = Change::Changed;
                    let nothing = seal.map(|seal| seal.digest(name, b""));
                    let is_told = [before, now].into_iter().all(|one| Some(one) != nothing);
                    sees == Sees::Contents && is_told && before != now
                });
            }
            all.extend(changes.into_iter().map(|(name, change)| Difference {
                part: *part,
                folder: String::new(),
                name,
                change,
            }));
        }
        let before = last.lists.iter().flat_map(|(part, lists)| {
            let lists = lists.iter();
            lists.map(move |(folder, id)| ((*part, folder.as_str()), id.as_str()))
        });
        let before: BTreeMap<(Part, &str), &str> = before.collect();
        let now = notes
            .lists
            .iter()
            .map(|((part, folder), list)| ((*part, folder.as_str()), list));
        let now: BTreeMap<(Part, &str), &List> = now.collect();
        let places: BTreeSet<(Part, &str)> = before.keys().chain(now.keys()).copied().collect();
        for place in places {
            let (part, folder) = place;
            let ends = (before.get(&place).copied(), now.get(&place).copied());
            let changes = self.changes(part, ends, seal, sees);
            all.extend(changes.into_iter().map(|(name, change)| Difference {
                part,
                folder: folder.to_owned(),
                name,
                change,
            }));
        }
        Differences {
            found: all,
            sees_only_names: !is_sealed_alike,
            had_no_key: last.mark.is_empty(),
        }
    }

    fn changes(
        &self,
        part: Part,
        (before, now): (Option<&str>, Option<&List>),
        seal: Option<&Seal>,
        sees: Sees,
    ) -> Vec<(String, Change)> {
        let is_whole = part.is_whole();
        let separator = part.separator();
        match (before, now) {
            (None, None) => Vec::new(),
            (None, Some(_)) if is_whole => vec![(String::new(), Change::Counted)],
            (Some(_), None) if is_whole => vec![(String::new(), Change::LeftOut)],
            (None, Some(list)) => {
                between(&Digests::new(), &self.digests(list, seal), Sees::Contents)
            }
            (Some(id), now) => {
                let now = now.map(|list| (self.id_of(list, seal), list));
                if now.as_ref().is_some_and(|(now, _)| now == id) {
                    return Vec::new();
                }
                let digests = now.map_or_default(|(_, list)| self.digests(list, seal));
                match self.before(id) {
                    Some(listed) => listed.changes(&digests, separator, sees),
                    None if sees == Sees::Contents => vec![(String::new(), Change::Changed)],
                    None => Vec::new(),
                }
            }
        }
    }

    pub(super) fn tidy(&self, root: &Path, knows: impl Fn(&str) -> bool) {
        if self.cannot_write.get().is_some() || self.seen(|seen| seen.written.is_empty()) {
            return;
        }
        let dir = self.dir.join(LISTS);
        let stamp = dir.join(TIDIED);
        let count = std::fs::read_dir(&dir).map_or(0, Iterator::count);
        let usual = std::fs::read_to_string(&stamp).ok();
        let usual: Option<usize> = usual.and_then(|text| text.trim().parse().ok());
        let is_due = crate::cache::older_than(&stamp, TIDY_EVERY);
        let is_fine =
            usual.is_some_and(|usual| count <= usual.saturating_add(SPARE_LISTS).saturating_mul(2));
        if is_fine && !is_due {
            return;
        }
        let mut used = BTreeSet::new();
        for path in files_in(&self.dir.join(FOLDER)) {
            let last = read_last(&path);
            let is_there = last
                .as_ref()
                .is_some_and(|last| knows(&last.task) && root.join(&last.folder).is_dir());
            if !is_there && crate::cache::older_than(&path, KEEP_NEW) {
                drop(std::fs::remove_file(&path));
                continue;
            }
            let lists = last.into_iter().flat_map(|last| last.lists);
            used.extend(lists.flat_map(|(_, lists)| lists.into_values()));
        }
        let mut kept = 0;
        for path in files_in(&dir) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if !used.contains(&*name) && crate::cache::older_than(&path, KEEP_NEW) {
                drop(std::fs::remove_file(&path));
            } else {
                kept += 1;
            }
        }
        drop(crate::cache::write_shared(
            &dir,
            &stamp,
            kept.to_string().as_bytes(),
        ));
    }
}

fn variable_in(parts: &BTreeMap<Part, Digests>, name: &str) -> Option<u64> {
    let mut parts = parts.iter().filter(|(part, _)| part.is_of_variables());
    parts.find_map(|(_, digests)| digests.get(name).copied())
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| !path.ends_with(TIDIED))
        .collect()
}

fn first_line(key: &str, length: u64) -> String {
    format!("{key} {length}\n")
}

fn read_last(path: &Path) -> Option<LastRun> {
    let text = crate::cache::read_shared(path).ok()?;
    let (start, text) = text.split_once('\n')?;
    let (key, length) = start.split_once(' ')?;
    if length.parse() != Ok(text.len()) {
        return None;
    }
    let mut last: LastRun = serde_json::from_str(text).ok()?;
    key.clone_into(&mut last.key);
    Some(last)
}

impl LastRun {
    pub(super) fn began_before(&self, path: &Path) -> bool {
        let found = std::fs::symlink_metadata(path).ok();
        found
            .and_then(|found| changed_at(&found))
            .is_some_and(|changed| changed >= u128::from(self.at))
    }

    pub(super) fn began_after(&self, path: &Path) -> bool {
        let Ok(found) = std::fs::symlink_metadata(path) else {
            return false;
        };
        let made = found.created().ok();
        let made = made.and_then(|made| Some(made.duration_since(UNIX_EPOCH).ok()?.as_millis()));
        made.or_else(|| changed_at(&found))
            .is_some_and(|made| made < u128::from(self.at))
    }
}

#[cfg(unix)]
fn changed_at(found: &std::fs::Metadata) -> Option<u128> {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = u64::try_from(found.ctime()).ok()?;
    let rest = u32::try_from(found.ctime_nsec()).ok()?;
    Some(Duration::new(seconds, rest).as_millis())
}

#[cfg(not(unix))]
fn changed_at(found: &std::fs::Metadata) -> Option<u128> {
    let since = |time: SystemTime| Some(time.duration_since(UNIX_EPOCH).ok()?.as_millis());
    since(found.created().ok()?).max(since(found.modified().ok()?))
}

pub(super) fn below(root: &Path, folder: &str, name: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in Path::new(folder).join(name).components() {
        match part {
            Component::ParentDir => _ = path.pop(),
            Component::CurDir => {}
            part => path.push(part),
        }
    }
    path
}

pub(super) fn inside_the_task(task: &str) -> String {
    format!("{INSIDE}tasks{INSIDE}{task}{INSIDE}")
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    use super::{
        Cache, Change, Digests, End, FOLDER, INSIDE, LISTS, Listed, MOST, Node, Notes, Part,
        SPARE_LISTS, Seal, Source, Store, TIDIED, Want, below, digest_of_a_file, files_in,
    };

    fn many(count: usize) -> Vec<(String, String)> {
        let name = |at: usize| format!("src/part{:02}/file{at:05}.ts", at % 50);
        let mut all: Vec<_> = (0..count)
            .map(|at| (name(at), format!("{at:064x}")))
            .collect();
        all.sort();
        all
    }

    fn node(id: &str) -> Node {
        Node {
            id: id.to_owned(),
            task: id.to_owned(),
            package: None,
            dir: "/nowhere".into(),
            spec: toml::from_str("run = \"true\"").unwrap(),
            deps: Vec::new(),
            upstream: Arc::default(),
            workspace: None,
        }
    }

    fn notes(store: &Store, files: &[(String, String)]) -> Notes {
        let mut notes = store.notes_to_keep(Want::Both);
        let hash = super::short(format!("{files:?}").as_bytes());
        let source = Source::Read(files.to_vec().into());
        notes.list(Part::Inputs, ".".to_owned(), &hash, source);
        notes
    }

    fn changes(
        root: &Path,
        before: &[(String, String)],
        now: &[(String, String)],
        key_of_now: &str,
    ) -> Vec<(String, Change)> {
        let cache = Cache::new(root);
        let store = Store::sealed_with(&cache, "k");
        let tea = node("tea");
        store.keep(&tea, ".".to_owned(), "a", End::Kept, &notes(&store, before));
        let store = Store::sealed_with(&cache, key_of_now);
        let last = store.load(&tea).unwrap();
        assert_eq!(last.key, "a");
        let found = store.differences(&last, &notes(&store, now)).found;
        found
            .into_iter()
            .map(|found| (found.name, found.change))
            .collect()
    }

    #[test]
    fn every_file_of_a_small_list_is_named() {
        let root = tempfile::tempdir().unwrap();
        let before = many(20);
        assert_eq!(changes(root.path(), &before, &before, "k"), []);
        let mut now = before.clone();
        now.retain(|(name, _)| !name.contains("file00003"));
        for (name, digest) in &mut now {
            if name.contains("file00004") {
                *digest = "f".repeat(64);
            }
        }
        now.push(("src/part05/new.ts".to_owned(), "1".repeat(64)));
        let gone = ("src/part03/file00003.ts".to_owned(), Change::Gone);
        let new = ("src/part05/new.ts".to_owned(), Change::New);
        assert_eq!(
            changes(root.path(), &before, &now, "k"),
            [
                gone.clone(),
                ("src/part04/file00004.ts".to_owned(), Change::Changed),
                new.clone(),
            ]
        );
        let elsewhere = changes(root.path(), &before, &now, "other");
        assert_eq!(elsewhere, [gone, new], "contents cannot be compared");
    }

    #[test]
    fn a_long_list_is_kept_by_folder_and_stays_small() {
        let root = tempfile::tempdir().unwrap();
        let before = many(MOST * 3);
        assert_eq!(changes(root.path(), &before, &before, "k"), []);
        let mut now = before.clone();
        now[0].1 = "f".repeat(64);
        let folder = vec![("src/part00/".to_owned(), Change::Changed)];
        assert_eq!(changes(root.path(), &before, &now, "k"), folder);
        assert_eq!(changes(root.path(), &before, &now, "other"), []);
        let flat: Digests = (0..=MOST).map(|at| (format!("{at}.txt"), 1)).collect();
        let listed = Listed::new(&flat, '/');
        assert_eq!((listed.depth, listed.digests.len()), (Some(0), 1));
    }

    #[test]
    fn a_file_that_may_be_run_now_has_another_digest() {
        let digest = "0123456789abcdef".repeat(4);
        assert_ne!(
            digest_of_a_file(&digest),
            digest_of_a_file(&format!("{digest}+x"))
        );
    }

    #[test]
    fn a_digest_needs_the_key_to_be_guessed() {
        let seal = |key: &str| Seal::of(&key.repeat(4)).unwrap();
        let (one, other) = (seal("0123456789abcdef"), seal("1123456789abcdef"));
        assert_ne!(one.mark, other.mark);
        assert_ne!(one.digest("CUP", b"tea"), other.digest("CUP", b"tea"));
        assert_ne!(one.digest("CUP", b"tea"), one.digest("POT", b"tea"));
        assert_ne!(one.digest("CUP", b"tea"), one.digest("CU", b"Ptea"));
        for bad in [
            "short",
            &"0".repeat(64),
            &"\0".repeat(64),
            &"kettles!".repeat(8),
        ] {
            assert!(Seal::of(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn nothing_is_noted_unless_it_is_wanted() {
        let mut notes = Notes::none();
        notes.add(Part::Task, "run", b"true");
        assert!(!notes.are_wanted() && notes.of(Part::Task).is_none());
    }

    #[test]
    fn a_path_leads_up_out_of_the_project_and_back() {
        let root = Path::new("/home/tea/shop/app");
        for (folder, name, path) in [
            (".", "a", "/home/tea/shop/app/a"),
            ("../lib", "a", "/home/tea/shop/lib/a"),
            ("..", "app/a", "/home/tea/shop/app/a"),
            ("pk/ui", "", "/home/tea/shop/app/pk/ui"),
        ] {
            assert_eq!(below(root, folder, name), Path::new(path));
        }
    }

    #[test]
    fn a_list_is_kept_once_and_goes_with_its_last_user() {
        let root = tempfile::tempdir().unwrap();
        let cache = Cache::new(root.path());
        let keep = |id: &str, count: usize| {
            let store = Store::sealed_with(&cache, "k");
            let notes = notes(&store, &many(count));
            store.keep(&node(id), ".".to_owned(), "a", End::Kept, &notes);
            store
        };
        let lists = || files_in(&cache.dir.join(LISTS)).len();
        let tasks = || files_in(&cache.dir.join(FOLDER)).len();
        drop(keep("tea", 3));
        drop(keep("milk", 3));
        assert_eq!((tasks(), lists()), (2, 1));
        for count in 4..=SPARE_LISTS {
            drop(keep("milk", count));
        }
        let long_ago = SystemTime::now() - Duration::from_hours(48);
        let age = |folder: &str| {
            for path in files_in(&cache.dir.join(folder)) {
                let file = std::fs::File::options().write(true).open(path).unwrap();
                file.set_modified(long_ago).unwrap();
            }
        };
        age(FOLDER);
        age(LISTS);
        let store = keep("cup", 2);
        store.tidy(root.path(), |task| task != "tea");
        assert_eq!((tasks(), lists()), (2, 2), "tea and its lists are gone");
        let stamp = cache.dir.join(LISTS).join(TIDIED);
        assert_eq!(std::fs::read_to_string(&stamp).unwrap(), "2");
        age(FOLDER);
        store.tidy(root.path(), |_| false);
        assert_eq!(tasks(), 2, "once a day is enough");
    }

    #[test]
    fn settings_are_named_by_their_place_in_the_file() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::sealed_with(&Cache::new(root.path()), "k");
        let noted = |run: &str| {
            let text = format!("[tasks.tea]\nrun = \"{run}\"\n");
            let texts = vec![("rasp.toml".to_owned(), text.clone())];
            let mut notes = store.notes_to_keep(Want::Both);
            let source = Source::Settings(Arc::new(texts));
            notes.list(Part::Settings, ".".to_owned(), &text, source);
            notes
        };
        let tea = node("tea");
        store.keep(&tea, ".".to_owned(), "a", End::Kept, &noted("one"));
        let last = store.load(&tea).unwrap();
        let names = |notes: &Notes| -> Vec<String> {
            let found = store.differences(&last, notes).found;
            found.into_iter().map(|found| found.name).collect()
        };
        assert_eq!(names(&noted("one")), [""; 0]);
        let run = format!("rasp.toml{INSIDE}tasks{INSIDE}tea{INSIDE}run");
        assert_eq!(names(&noted("two")), ["rasp.toml".to_owned(), run]);
    }
}
