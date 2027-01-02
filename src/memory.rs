use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::IsTerminal as _;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::cache::{self, FileState, Later, Seen, Stamp};
use crate::config::Config;
use crate::engine;
use crate::python::Reach;
use crate::survey::{Follow, Trail};

mod answer;

pub(crate) use answer::{Formatted, Linted};

const FOLDER: &str = "memory";
const MAX_RECORDS: usize = 8;
const READ_VARIABLES: &[&str] = &[
    "CI",
    "CI_PROJECT_DIR",
    "COLORTERM",
    "FORCE_COLOR",
    "GITHUB_ACTIONS",
    "HOME",
    "NO_COLOR",
    "TERM",
];
const READ_FAMILIES: &[&str] = &["CLICOLOR", "GIT_", "RASP_", "RUFF_", "XDG_"];
const RUFF_CONFIGS: &[&str] = &[".ruff.toml", "ruff.toml", "pyproject.toml"];
const GIT: &str = ".git";
const MAX_GIT_FOLDERS: usize = 256;

pub(crate) const HIDDEN_BY_IGNORES: &[&str] = &[
    ".gitignore",
    ".ignore",
    ".raspignore",
    ".rasp.toml",
    ".ruff.toml",
    "pyproject.toml",
    "__init__.py",
    "pyvenv.cfg",
    "rasp.toml",
    "ruff.toml",
    GIT,
];
const ONLY_THERE: &[&str] = &[".jj"];
const MACHINE: &[&str] = &["/.dockerenv", "/run/.containerenv"];

#[derive(Debug, Clone, Copy)]
pub(crate) enum Command {
    Lint,
    Format,
}

impl Command {
    const fn name(self) -> &'static str {
        match self {
            Self::Lint => "lint",
            Self::Format => "fmt",
        }
    }

    const fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Lint => &[
                "--no-fix",
                "-q",
                "--quiet",
                "--exit-zero",
                "--deny-warnings",
                "--output-format",
                "--format",
                "-f",
            ],
            Self::Format => &[
                "--check",
                "-l",
                "--list-different",
                "-q",
                "--quiet",
                "--output-format",
            ],
        }
    }

    fn knows(self, args: &[OsString]) -> bool {
        let mut args = args.iter();
        let mut dry = matches!(self, Self::Lint);
        while let Some(arg) = args.next() {
            let Some(text) = arg.to_str() else {
                return false;
            };
            let (flag, value) = text
                .split_once('=')
                .map_or((text, None), |(flag, value)| (flag, Some(value)));
            if text == "." {
                continue;
            }
            if !self.flags().contains(&flag) {
                return false;
            }
            dry |= matches!(flag, "--check" | "-l" | "--list-different");
            let takes_value = matches!(flag, "--output-format" | "--format" | "-f");
            if takes_value != value.is_some() && (!takes_value || args.next().is_none()) {
                return false;
            }
        }
        dry
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Folder {
    path: PathBuf,
    stamp: Stamp,
    names: Vec<(OsString, Stamp)>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Evidence {
    around: Vec<(PathBuf, Seen)>,
    folders: Vec<Folder>,
    packages: Vec<(PathBuf, bool)>,
    environments: Vec<(PathBuf, bool)>,
}

const MANY: usize = 64;
const AT_ONCE: usize = 32;

impl Evidence {
    fn hold(&self) -> bool {
        let is_same =
            |folder: &Folder| cache::unchanged(&folder.path, &folder.stamp, &folder.names);
        self.around.iter().all(|(path, was)| match was {
            Seen::Names(_) => cache::names(path) == *was,
            _ => Seen::now(path) == *was,
        }) && self
            .packages
            .iter()
            .all(|(dir, was)| engine::is_jvm_package(dir) == *was)
            && self
                .environments
                .iter()
                .all(|(dir, was)| engine::is_virtualenv(dir) == *was)
            && if self.folders.len() >= MANY && rasp_write::has_workers() {
                self.folders.par_iter().with_min_len(AT_ONCE).all(is_same)
            } else {
                self.folders.iter().all(is_same)
            }
    }
}

#[derive(Debug)]
struct Watched {
    since: SystemTime,
    later: Later,
    around: Vec<(PathBuf, Seen)>,
    index: Option<(PathBuf, Seen)>,
}

#[derive(Debug)]
pub(crate) struct Memory {
    command: Command,
    root: PathBuf,
    name: String,
    named: Vec<PathBuf>,
    excludes: bool,
    watched: OnceLock<Option<Watched>>,
}

fn environment(hash: &mut cache::Hasher) {
    let mut variables: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| {
            let bytes = name.as_encoded_bytes();
            let family = |family: &&str| bytes.starts_with(family.as_bytes());
            READ_VARIABLES.iter().any(|known| name == known) || READ_FAMILIES.iter().any(family)
        })
        .collect();
    variables.sort_unstable();
    for (name, value) in &variables {
        hash.part(name.as_encoded_bytes());
        hash.part(value.as_encoded_bytes());
    }
}

impl Memory {
    pub(crate) fn of(
        command: Command,
        args: &[OsString],
        root: &Path,
        config: &Config,
    ) -> Option<Self> {
        if !cfg!(all(unix, feature = "python"))
            || cache::disabled()
            || rasp_write::notes_reads()
            || crate::variables::is_on("RUFF_NO_CACHE")
            || !command.knows(args)
        {
            return None;
        }
        let named = source_folders(&config.lint.python, root)?;
        let mut hash = cache::Hasher::of_this_build();
        hash.part(command.name().as_bytes());
        hash.part(root.as_os_str().as_encoded_bytes());
        for arg in args {
            hash.part(arg.as_encoded_bytes());
        }
        hash.part(&[
            u8::from(std::io::stdout().is_terminal()),
            u8::from(std::io::stderr().is_terminal()),
        ]);
        hash.part(format!("{config:?}").as_bytes());
        environment(&mut hash);
        Some(Self {
            command,
            name: format!("{:032x}.bin", hash.finish()),
            root: root.to_path_buf(),
            named,
            excludes: !config.files.exclude.is_empty(),
            watched: OnceLock::new(),
        })
    }

    pub(crate) const fn follows(&self) -> Follow {
        match self.command {
            Command::Lint if !self.excludes => Follow::LikeGit,
            Command::Lint | Command::Format => Follow::PastGlobalIgnores,
        }
    }

    pub(crate) fn recall<T: DeserializeOwned>(&self) -> Option<T> {
        let file = cache::ruff_folder(&self.root)?
            .join(FOLDER)
            .join(&self.name);
        let bytes = cache::read_checked(&file)?;
        let (seen, answer): (Evidence, &[u8]) = postcard::take_from_bytes(&bytes).ok()?;
        if !seen.hold() {
            return None;
        }
        postcard::from_bytes(answer).ok()
    }

    pub(crate) fn sees_workflows(&self, trail: &Trail) -> bool {
        let github = self.root.join(".github");
        let workflows = github.join("workflows");
        let sees = |folder: &Path| {
            !folder.is_dir() || trail.folders.iter().any(|(path, _)| path == folder)
        };
        let listed: std::io::Result<Vec<PathBuf>> = if workflows.is_dir() {
            std::fs::read_dir(&workflows)
                .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
        } else {
            Ok(Vec::new())
        };
        sees(&github) && sees(&workflows) && listed.is_ok_and(|listed| holds_all(trail, &listed))
    }

    pub(crate) fn watch(&self) {
        engine::note_entered();
        _ = self.watched.get_or_init(|| Watched::now(&self.root));
        rasp_write::pause_at("remembering");
    }

    pub(crate) fn record<T: Serialize>(
        &self,
        trail: Trail,
        reach: &Reach,
        answer: &T,
        size: usize,
    ) -> Option<Record> {
        rasp_write::pause_at("remembered");
        let watched = self.watched.get()?.as_ref()?;
        if crate::skipped::any()
            || crate::keep::has_left()
            || !cache::keeps_folder_times(&self.root)
            || !on_one_device(&trail)
            || !reach.ignores_like_git
            || !holds_all(&trail, &reach.files)
            || !holds_all(&trail, reach.links.iter())
            || !holds_entered(&trail)
            || may_enter_vendored(&trail)
            || holds_a_config_beside(&self.root, &trail)
            || !watched.held()
        {
            return None;
        }
        let mut around = watched.around.clone();
        let configs = trail.files.iter().map(|(path, _)| path);
        let outside = around
            .iter()
            .filter(|(_, seen)| matches!(seen, Seen::File(_)))
            .map(|(path, _)| path);
        let mut named = self.named.clone();
        for config in configs
            .chain(outside)
            .filter(|path| RUFF_CONFIGS.iter().any(|name| path.ends_with(name)))
        {
            named.extend(named_by(config, &self.root, &trail)?);
        }
        named.extend(reach.sources.iter().chain(&reach.modules).cloned());
        let (folders, lists) = crate::keep::looked_into();
        named.extend(folders);
        let mut late: Vec<(PathBuf, Seen)> = trail
            .configs
            .iter()
            .map(|config| (config.clone(), Seen::now(config)))
            .collect();
        late.extend(lists.into_iter().map(|list| {
            let seen = Seen::now(&list);
            (list, seen)
        }));
        let unseen = unseen_folders(&self.root, &trail, &named, watched.since, &mut late)?;
        for (git, _) in trail.files.iter().filter(|(path, _)| path.ends_with(GIT)) {
            look_into_git(git, reach.enters_git.then_some(watched.since), &mut late)?;
        }
        let mut indexes = BTreeSet::new();
        for (folder, _) in trail
            .folders
            .iter()
            .filter(|(path, _)| engine::asks_git(path))
        {
            indexes.extend(engine::index_asked_for(folder));
            let manifest = folder.with_file_name("package.json");
            let seen = Seen::now(&manifest);
            late.push((manifest, seen));
        }
        if indexes.iter().any(|index| is_split(index)) {
            return None;
        }
        for index in indexes {
            match &watched.index {
                Some((own, seen)) if *own == index => around.push((index, seen.clone())),
                _ => {
                    let seen = Seen::now(&index);
                    late.push((index, seen));
                }
            }
        }
        let known: HashSet<PathBuf> = around.iter().map(|(path, _)| path.clone()).collect();
        late.retain(|(path, seen)| matches!(seen, Seen::Names(_)) || !known.contains(path));
        if !late
            .iter()
            .all(|(path, seen)| was_so(path, seen, watched.since))
        {
            return None;
        }
        around.append(&mut late);
        let settled = |seen: &Seen| match seen {
            Seen::File(stamp) => stamp.known(),
            Seen::Nothing | Seen::Folder | Seen::Names(_) => true,
            Seen::Unclear => false,
        };
        if !around.iter().all(|(_, seen)| settled(seen)) {
            return None;
        }
        let (packages, environments) = (trail.packages.clone(), trail.environments.clone());
        let same = |(dir, was): &(PathBuf, bool), is: fn(&Path) -> bool| is(dir) == *was;
        if !packages
            .iter()
            .all(|known| same(known, engine::is_jvm_package))
            || !environments
                .iter()
                .all(|known| same(known, engine::is_virtualenv))
        {
            return None;
        }
        let mut evidence = postcard::to_stdvec(&Evidence {
            around,
            folders: grouped(trail, unseen, watched.since)?,
            packages,
            environments,
        })
        .ok()?;
        evidence.reserve(size);
        let bytes = postcard::to_extend(answer, evidence).ok()?;
        let folder = cache::ruff_cache(&self.root)?.join(FOLDER);
        Some(Record {
            file: folder.join(&self.name),
            folder,
            bytes,
        })
    }
}

pub(crate) struct Record {
    folder: PathBuf,
    file: PathBuf,
    bytes: Vec<u8>,
}

impl Record {
    pub(crate) fn with<T: Serialize>(mut self, more: &T) -> Option<Self> {
        self.bytes = postcard::to_extend(more, self.bytes).ok()?;
        Some(self)
    }

    pub(crate) fn keep(self) {
        if crate::skipped::any() || rasp_write::create_folders(&self.folder).is_err() {
            return;
        }
        if cache::write_checked(&self.folder, &self.file, self.bytes).is_ok() {
            forget_oldest(&self.folder);
        }
    }
}

fn on_one_device(trail: &Trail) -> bool {
    let mut devices = trail.folders.iter().map(|(_, stamp)| stamp.device());
    let first = devices.next();
    devices.all(|device| Some(device) == first)
}

fn holds_a_config_beside(root: &Path, trail: &Trail) -> bool {
    let mut folders = trail.folders.iter();
    folders.any(|(folder, _)| !root.starts_with(folder) && crate::config::has_file(folder))
}

pub(crate) fn holds_all<'a>(trail: &Trail, files: impl IntoIterator<Item = &'a PathBuf>) -> bool {
    let mut files = files.into_iter().peekable();
    if files.peek().is_none() {
        return true;
    }
    let known = trail.sizes();
    files.all(|file| known.contains_key(file.as_os_str()))
}

fn holds_entered(trail: &Trail) -> bool {
    let walked = trail.folder_names();
    let left_out: HashSet<&Path> = trail
        .packages
        .iter()
        .map(|(path, _)| path.as_path())
        .filter(|path| !walked.contains(path.as_os_str()))
        .collect();
    engine::entered().iter().all(|folder| {
        walked.contains(folder.as_os_str()) || folder.ancestors().any(|dir| left_out.contains(dir))
    })
}

fn was_so(path: &Path, seen: &Seen, since: SystemTime) -> bool {
    match seen {
        Seen::File(stamp) => stamp.is_older_than(since),
        Seen::Nothing => path
            .ancestors()
            .skip(1)
            .find_map(|folder| Some((folder, std::fs::metadata(folder).ok()?)))
            .is_some_and(|(folder, meta)| FileState::of(folder, &meta).stamp.is_older_than(since)),
        Seen::Folder | Seen::Names(_) => true,
        Seen::Unclear => false,
    }
}

fn may_enter_vendored(trail: &Trail) -> bool {
    let walked = trail.folder_names();
    let left_out: HashSet<&OsStr> = trail
        .packages
        .iter()
        .filter(|(path, _)| !walked.contains(path.as_os_str()))
        .filter_map(|(path, _)| path.file_name())
        .collect();
    !left_out.is_empty()
        && trail
            .folders
            .iter()
            .filter_map(|(path, _)| path.file_name())
            .any(|name| left_out.contains(name))
}

fn is_split(index: &Path) -> bool {
    let shared = |entry: std::io::Result<std::fs::DirEntry>| {
        entry.is_ok_and(|entry| {
            let name = entry.file_name();
            name.as_encoded_bytes().starts_with(b"sharedindex.")
        })
    };
    index
        .parent()
        .and_then(|git| std::fs::read_dir(git).ok())
        .is_some_and(|mut entries| entries.any(shared))
}

fn unseen_folders(
    root: &Path,
    trail: &Trail,
    named: &[PathBuf],
    since: SystemTime,
    files: &mut Vec<(PathBuf, Seen)>,
) -> Option<Vec<Folder>> {
    let walked = trail.folder_names();
    let device = trail.folders.first()?.1.device();
    let unseen: BTreeSet<&Path> = named
        .iter()
        .flat_map(|folder| {
            folder
                .ancestors()
                .take_while(|path| !walked.contains(path.as_os_str()) && !root.starts_with(path))
        })
        .collect();
    let mut found = Vec::new();
    for path in unseen {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_dir() => {
                let stamp = FileState::of(path, &meta).stamp;
                if !stamp.is_older_than(since) || stamp.device() != device {
                    return None;
                }
                found.push(Folder {
                    path: path.to_path_buf(),
                    stamp,
                    names: Vec::new(),
                });
            }
            Ok(_) => files.push((path.to_path_buf(), Seen::now(path))),
            Err(_) if Seen::now(path) == Seen::Nothing => {}
            Err(_) => return None,
        }
    }
    Some(found)
}

fn grouped(trail: Trail, unseen: Vec<Folder>, since: SystemTime) -> Option<Vec<Folder>> {
    let mut places: FxHashMap<OsString, usize> = FxHashMap::default();
    places.reserve(trail.folders.len());
    let mut grouped: Vec<Folder> = Vec::with_capacity(trail.folders.len());
    for (path, stamp) in trail.folders {
        let seen_twice = places
            .insert(path.clone().into_os_string(), grouped.len())
            .is_some();
        if !stamp.is_older_than(since) || seen_twice {
            return None;
        }
        grouped.push(Folder {
            path,
            stamp,
            names: Vec::new(),
        });
    }
    let own = |path: &Path| !path.ends_with(GIT);
    for (path, stamp) in trail.files.into_iter().filter(|(path, _)| own(path)) {
        if !stamp.is_older_than(since) {
            return None;
        }
        let (folder, name) = engine::folder_and_name(&path)?;
        let folder = grouped.get_mut(*places.get(folder)?)?;
        folder.names.push((name.to_owned(), stamp));
    }
    grouped.extend(unseen);
    Some(grouped)
}

fn forget_oldest(folder: &Path) {
    let mut records: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    if records.len() <= MAX_RECORDS {
        return;
    }
    records.sort_unstable();
    let extra = records.len() - MAX_RECORDS;
    for (_, path) in records.into_iter().take(extra) {
        drop(std::fs::remove_file(path));
    }
}

impl Watched {
    fn now(root: &Path) -> Option<Self> {
        Some(Self {
            since: SystemTime::now(),
            later: Later::from_now(),
            around: look_around(root)?,
            index: engine::index_asked_for(&root.join("any")).map(|index| {
                let seen = Seen::now(&index);
                (index, seen)
            }),
        })
    }

    fn held(&self) -> bool {
        let mut later = self.later.clone();
        self.around
            .iter()
            .filter(|(_, seen)| matches!(seen, Seen::Nothing))
            .all(|(path, _)| later.held(path))
    }
}

fn look_around(root: &Path) -> Option<Vec<(PathBuf, Seen)>> {
    let mut places: BTreeSet<PathBuf> = root
        .ancestors()
        .flat_map(|dir| {
            HIDDEN_BY_IGNORES
                .iter()
                .chain(ONLY_THERE)
                .map(|name| dir.join(name))
        })
        .collect();
    places.extend(MACHINE.iter().map(PathBuf::from));
    let strategy = etcetera::choose_base_strategy().ok()?;
    let ruff = etcetera::BaseStrategy::config_dir(&strategy).join("ruff");
    places.extend(RUFF_CONFIGS.iter().map(|name| ruff.join(name)));
    places.extend(git_configs());
    places.extend(ignore::gitignore::gitconfig_excludes_path());
    let mut around: Vec<(PathBuf, Seen)> = places
        .into_iter()
        .map(|path| {
            let seen = Seen::now(&path);
            (path, seen)
        })
        .collect();
    let gits: Vec<PathBuf> = around
        .iter()
        .filter(|(path, seen)| path.ends_with(GIT) && !matches!(seen, Seen::Nothing))
        .map(|(path, _)| path.clone())
        .collect();
    for git in gits {
        look_into_git(&git, None, &mut around)?;
    }
    Some(around)
}

fn git_configs() -> impl Iterator<Item = PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let home = std::env::home_dir();
    let under_home = |rest: &str| home.as_ref().map(|home| home.join(rest));
    [
        set("GIT_CONFIG_GLOBAL").map(PathBuf::from),
        under_home(".gitconfig"),
        set("XDG_CONFIG_HOME").map(|dir| PathBuf::from(dir).join("git/config")),
        under_home(".config/git/config"),
        Some(set("GIT_CONFIG_SYSTEM").map_or_else(|| "/etc/gitconfig".into(), PathBuf::from)),
    ]
    .into_iter()
    .flatten()
}

fn look_into_git(
    git: &Path,
    enters: Option<SystemTime>,
    around: &mut Vec<(PathBuf, Seen)>,
) -> Option<()> {
    let look = |path: PathBuf| {
        let seen = Seen::now(&path);
        (path, seen)
    };
    let kind = Seen::now(git);
    match kind {
        Seen::File(_) => {
            around.push((git.to_path_buf(), kind));
            let text = rasp_write::read_disk_to_string(git).ok()?;
            let Some(own) = text.lines().next()?.strip_prefix("gitdir: ") else {
                return Some(());
            };
            for own in [git.parent()?.join(own), std::path::absolute(own).ok()?] {
                let common = own.join("commondir");
                around.push(look(common.clone()));
                around.push(look(own.join("info/exclude")));
                if let Ok(text) = rasp_write::read_disk_to_string(&common) {
                    around.push(look(own.join(text.lines().next()?).join("info/exclude")));
                }
            }
        }
        Seen::Folder => {
            around.push((git.to_path_buf(), Seen::Folder));
            around.push(look(git.join("info/exclude")));
            if let Some(since) = enters {
                look_at_names(git, since, around)?;
            }
        }
        Seen::Nothing => {}
        Seen::Names(_) | Seen::Unclear => return None,
    }
    Some(())
}

fn look_at_names(git: &Path, since: SystemTime, around: &mut Vec<(PathBuf, Seen)>) -> Option<()> {
    let mut folders = vec![git.to_path_buf()];
    let mut looked = 0;
    while let Some(folder) = folders.pop() {
        looked += 1;
        let stamp = FileState::of(&folder, &std::fs::metadata(&folder).ok()?).stamp;
        if looked > MAX_GIT_FOLDERS || !stamp.is_older_than(since) {
            return None;
        }
        for entry in std::fs::read_dir(&folder).ok()? {
            let entry = entry.ok()?;
            let kind = entry.file_type().ok()?;
            if kind.is_dir() && !(looked == 1 && entry.file_name() == "objects") {
                folders.push(entry.path());
            }
        }
        let names = cache::names(&folder);
        around.push((folder, names));
    }
    Some(())
}

fn named_by(config: &Path, root: &Path, trail: &Trail) -> Option<Vec<PathBuf>> {
    let mut left = vec![config.to_path_buf()];
    let mut read = HashSet::new();
    let mut named = Vec::new();
    while let Some(config) = left.pop() {
        if !read.insert(config.clone()) {
            continue;
        }
        let table: toml::Table = rasp_write::read_disk_to_string(&config)
            .ok()?
            .parse()
            .ok()?;
        let ruff = if config.ends_with("pyproject.toml") {
            table
                .get("tool")
                .and_then(|tool| tool.get("ruff"))
                .and_then(toml::Value::as_table)
        } else {
            Some(&table)
        };
        let Some(ruff) = ruff else {
            continue;
        };
        let folder = config.parent()?;
        named.extend(source_folders(ruff, folder)?);
        named.extend(source_folders(ruff, root)?);
        let Some(extend) = ruff.get("extend") else {
            continue;
        };
        let next = without_links(&folder.join(fixed(extend)?))?;
        if !trail.files.iter().any(|(path, _)| *path == next) {
            return None;
        }
        left.push(next);
    }
    Some(named)
}

fn without_links(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() {
                    return None;
                }
            }
            _ => plain.push(part),
        }
    }
    (path.canonicalize().ok()? == plain).then_some(plain)
}

fn source_folders(ruff: &toml::Table, base: &Path) -> Option<Vec<PathBuf>> {
    if let Some(folder) = ruff.get("cache-dir") {
        _ = fixed(folder)?;
    }
    ["src", "namespace-packages"]
        .iter()
        .filter_map(|key| ruff.get(*key))
        .flat_map(|value| value.as_array().map_or(&[][..], Vec::as_slice))
        .map(|entry| Some(base.join(fixed(entry)?)))
        .collect()
}

fn fixed(value: &toml::Value) -> Option<&str> {
    value
        .as_str()
        .filter(|text| !text.contains(['$', '~', '*', '?', '[', ']']))
}
