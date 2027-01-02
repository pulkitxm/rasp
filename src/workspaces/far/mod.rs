mod above;
mod code;
mod gradle;
mod manifests;
mod names;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_json::Value as Json;

pub(crate) use self::above::expanded;
use self::manifests::Format;
use self::names::Names;
use super::{Package, Upstream, Workspace, detect, global_files};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    Sure,
    Project,
    Top,
    Seen,
    Tracked,
}

impl Way {
    const fn is_seen(self) -> bool {
        matches!(self, Self::Seen | Self::Tracked)
    }
}

#[derive(Debug)]
struct Mention {
    groups: Vec<Vec<String>>,
    way: Way,
    may_doubt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Sources {
    #[default]
    Scripts,
    Go,
}

impl Sources {
    const fn settings(self) -> &'static [&'static str] {
        match self {
            Self::Scripts => &["tsconfig.json", "jsconfig.json"],
            Self::Go => &["go.mod"],
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Aliases {
    targets: BTreeMap<String, BTreeSet<PathBuf>>,
    patterns: BTreeMap<String, BTreeSet<(String, String)>>,
    lengths: BTreeSet<usize>,
    bases: BTreeSet<PathBuf>,
    sources: Sources,
}

const ENDS_OF_SCRIPTS: [&str; 8] = ["", ".ts", ".tsx", ".d.ts", ".js", ".jsx", ".mts", ".vue"];

impl Aliases {
    fn is_empty(&self) -> bool {
        self.targets.is_empty() && self.patterns.is_empty() && self.bases.is_empty()
    }

    fn add(&mut self, needle: &str, end: &str, target: PathBuf) {
        let is_filled = self.sources == Sources::Scripts && !needle.is_empty();
        let pattern = target
            .to_str()
            .filter(|text| is_filled && text.contains('*') && !text.ends_with("/*"))
            .map(str::to_owned);
        if let Some(pattern) = pattern {
            let patterns = self.patterns.entry(needle.to_owned()).or_default();
            _ = patterns.insert((pattern, end.to_owned()));
            return;
        }
        _ = self.lengths.insert(needle.len());
        let targets = self.targets.entry(needle.to_owned()).or_default();
        _ = targets.insert(target);
    }

    fn used_by(&self, names: &Names) -> BTreeSet<&PathBuf> {
        let starts = names.of_kind(self.sources).flat_map(|name| {
            let lengths = self.lengths.iter();
            lengths.filter_map(|length| {
                let (start, rest) = name.split_at_checked(*length)?;
                let is_whole = rest.is_empty() || rest.starts_with('/');
                (self.sources == Sources::Scripts || is_whole).then_some(start)
            })
        });
        let found = starts.filter_map(|start| self.targets.get(start));
        found.flatten().collect()
    }

    fn filled_by(&self, names: &Names) -> BTreeSet<Filled<'_>> {
        let mut found = BTreeSet::new();
        for (needle, patterns) in &self.patterns {
            let rests = names
                .of_kind(self.sources)
                .filter_map(|name| name.strip_prefix(needle.as_str()));
            for rest in rests {
                found.extend(patterns.iter().map(|(text, end)| {
                    let rest = rest.strip_suffix(end.as_str()).unwrap_or(rest);
                    let start = without_glob(text);
                    let any = rest.split_once("${").map(|(before, _)| {
                        let narrowed = text.replacen('*', &format!("{before}*"), 1);
                        narrowed.get(start.len()..).unwrap_or_default().to_owned()
                    });
                    Filled {
                        path: PathBuf::from(text.replacen('*', rest, 1)),
                        start,
                        any,
                    }
                }));
            }
        }
        found
    }

    fn below_the_bases(&self, names: &Names) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        for base in &self.bases {
            let inner: HashSet<std::ffi::OsString> = rasp_write::folder_if_allowed(base)
                .iter()
                .map(std::fs::DirEntry::file_name)
                .collect();
            let parts = |name: &&String| name.split_once('/').map(|(first, _)| first.to_owned());
            let is_there = |name: &&String| {
                parts(name).is_some_and(|first| inner.contains(OsStr::new(&first)))
            };
            let names = names.of_kind(self.sources).filter(is_there);
            found.extend(names.filter_map(|name| {
                let mut files = ENDS_OF_SCRIPTS.iter();
                files.find_map(|end| real(&base.join(format!("{name}{end}"))))
            }));
        }
        found
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Filled<'a> {
    path: PathBuf,
    start: &'a str,
    any: Option<String>,
}

#[derive(Debug, Default)]
struct Mentions {
    folder: PathBuf,
    all: Vec<Mention>,
    aliases: Arc<Aliases>,
    composer: Vec<String>,
    patterns: Vec<String>,
    packages: BTreeSet<String>,
    root: Option<String>,
    wanted_of_maven: BTreeSet<String>,
    properties: BTreeMap<String, String>,
    is_broken: bool,
    is_outside: bool,
    depth: usize,
}

impl Mentions {
    fn at(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
            ..Self::default()
        }
    }

    fn add(&mut self, groups: Vec<Vec<String>>, way: Way, may_doubt: bool) {
        self.all.push(Mention {
            groups,
            way,
            may_doubt,
        });
    }

    fn sure(&mut self, path: &str) {
        self.first_of(&[path.to_owned()]);
    }

    fn first_of(&mut self, paths: &[String]) {
        self.add(vec![paths.to_vec()], Way::Sure, false);
    }

    fn sure_of_the_top(&mut self, path: &str, is_of_the_top: bool) {
        let way = if is_of_the_top { Way::Top } else { Way::Sure };
        self.add(vec![vec![path.to_owned()]], way, false);
    }

    fn project(&mut self, path: &str) {
        self.add(vec![vec![path.to_owned()]], Way::Project, false);
    }

    fn one_of(&mut self, groups: Vec<Vec<String>>, is_of_the_top: bool, may_doubt: bool) {
        let way = if is_of_the_top { Way::Top } else { Way::Sure };
        self.add(groups, way, may_doubt);
    }

    fn seen(&mut self, path: &str) {
        let is_up = |part: &str| part == "..";
        if path.split(['/', '\\']).any(is_up) && !path.contains(['\n', '\r']) {
            self.add(vec![vec![path.to_owned()]], Way::Seen, false);
        }
    }

    fn seen_beside(&mut self, path: &str) {
        let is_path = path.contains(['.', '/']) && !path.contains(['\n', '\r']);
        if self.is_outside && is_path {
            self.add(vec![vec![path.to_owned()]], Way::Seen, false);
        } else {
            self.seen(path);
        }
    }

    fn alias(&mut self, alias: &str, end: &str, path: &str) {
        let target = self.folder.join(path);
        Arc::make_mut(&mut self.aliases).add(alias, end, target);
    }

    fn base(&mut self, path: &str) {
        if let Some(base) = real(&self.folder.join(path)) {
            _ = Arc::make_mut(&mut self.aliases).bases.insert(base);
        }
    }

    fn package_of(&mut self, path: &str) {
        let length = if path.starts_with('@') { 2 } else { 1 };
        let parts: Vec<&str> = path.split('/').take(length).collect();
        _ = self.packages.insert(parts.join("/"));
    }

    fn below_the_root(&mut self, path: &str) {
        let Some(below) = self
            .root
            .as_deref()
            .and_then(|root| path.strip_prefix(root))
        else {
            return self.seen_beside(path);
        };
        let is_written = |part: &str| MADE_BY_GRADLE.contains(&part);
        let way = if below.split('/').any(is_written) {
            Way::Tracked
        } else {
            Way::Seen
        };
        if !path.contains(['\n', '\r']) {
            self.add(vec![vec![path.to_owned()]], way, false);
        }
    }

    fn packages_of_composer(&mut self, url: &str) {
        self.composer.push(url.to_owned());
    }

    fn seen_from_here(&self, path: &str) -> String {
        self.folder.join(path).to_string_lossy().replace('\\', "/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    pub(crate) dir: PathBuf,
    pub(crate) others: Vec<String>,
    pub(crate) is_a_guess: bool,
    pub(crate) is_whole: bool,
}

const MADE_BY_GRADLE: [&str; 5] = [".gradle", "build", "dist", "node_modules", "out"];

const MADE_BY_TOOLS: [&str; 8] = [
    "node_modules",
    ".build",
    ".dart_tool",
    ".gradle",
    ".mypy_cache",
    ".pytest_cache",
    ".venv",
    "__pycache__",
];

fn made_in(folder: &Path) -> Vec<String> {
    if folder.ancestors().any(|at| at.join(".git").exists()) {
        return Vec::new();
    }
    let names: Vec<String> = rasp_write::folder_if_allowed(folder)
        .iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let has = |ends: &[&str]| {
        names
            .iter()
            .any(|name| ends.iter().any(|end| name.ends_with(end)))
    };
    let mut made = MADE_BY_TOOLS.to_vec();
    if has(&["Cargo.toml", "pom.xml"]) {
        made.push("target");
    }
    if has(&[
        "build.gradle",
        "build.gradle.kts",
        "pubspec.yaml",
        "CMakeLists.txt",
    ]) {
        made.push("build");
    }
    if has(&[".csproj", ".fsproj", ".vbproj"]) {
        made.extend(["bin", "obj"]);
    }
    made.iter().map(|name| format!("!**/{name}/**")).collect()
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Direct {
    pub(crate) places: BTreeSet<Place>,
    pub(crate) files: BTreeSet<PathBuf>,
    pub(crate) named_by: BTreeMap<PathBuf, PathBuf>,
    pub(crate) doubt: Option<String>,
    pub(crate) around: BTreeSet<PathBuf>,
    named: BTreeSet<PathBuf>,
    linked: BTreeSet<PathBuf>,
}

pub(crate) fn is_manifest(name: &str) -> bool {
    manifests::format_of(name).is_some()
}

fn read(path: &Path) -> Option<String> {
    rasp_write::own_text(path)
}

fn real(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

fn as_written(folder: &Path, text: &str) -> PathBuf {
    let mut path = folder.to_path_buf();
    for part in Path::new(text).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = path.pop(),
            part => path.push(part),
        }
    }
    path
}

const FOLDERS_OF_SETTINGS: [&str; 3] = [".cargo", ".config", "gradle"];

fn without_glob(path: &str) -> &str {
    let Some(at) = path.find(['*', '?', '[', '{']) else {
        return path;
    };
    let start = path.get(..at).unwrap_or_default();
    start
        .rfind('/')
        .and_then(|end| start.get(..end))
        .unwrap_or(".")
}

const OF_THE_SYSTEM: [&str; 10] = [
    "/", "/Users", "/etc", "/home", "/opt", "/private", "/root", "/tmp", "/usr", "/var",
];

fn is_of_the_system(path: &Path) -> bool {
    static OWN: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
        let folders = [Some(std::env::temp_dir()), std::env::home_dir()];
        folders
            .into_iter()
            .flatten()
            .filter_map(|folder| real(&folder))
            .collect()
    });
    OF_THE_SYSTEM.iter().any(|name| path == Path::new(name))
        || path.parent().is_none()
        || OWN.iter().any(|own| path == own)
}

const MADE: [&str; 8] = [
    "_build",
    "build",
    "deps",
    "dist",
    "node_modules",
    "obj",
    "out",
    "target",
];

fn is_made(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| MADE.iter().any(|made| name == *made))
}

fn is_installed(path: &Path, from: &Path) -> bool {
    let mut steps = from.components();
    let apart = path
        .components()
        .skip_while(|part| steps.next() == Some(*part));
    apart.into_iter().any(|part| {
        [".git", ".rasp", "node_modules"]
            .iter()
            .any(|name| part.as_os_str() == *name)
    })
}

fn holds_a_package(folder: &Path) -> bool {
    rasp_write::folder_if_allowed(folder)
        .iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .any(|name| name == "project.json" || is_manifest(&name))
}

fn package_of(file: &Path, base: &Path) -> PathBuf {
    let start = if file.is_dir() {
        Some(file)
    } else {
        file.parent()
    };
    let start = start.unwrap_or(file);
    start
        .ancestors()
        .take_while(|folder| *folder != base && folder.starts_with(base))
        .find(|folder| holds_a_package(folder))
        .unwrap_or(start)
        .to_path_buf()
}

fn links_to(path: &Path, top: &Path) -> Vec<PathBuf> {
    const MOST: usize = 40;
    let mut found = Vec::new();
    for at in path.ancestors().take_while(|at| *at != top) {
        let rest = path.strip_prefix(at).unwrap_or(path);
        let mut at = at.to_path_buf();
        for _ in 0..MOST {
            let Ok(target) = std::fs::read_link(&at) else {
                break;
            };
            found.push(at.clone());
            let folder = at.parent().unwrap_or(&at);
            at = crate::engine::without_parents(&folder.join(target));
            found.push(at.join(rest).components().collect());
        }
    }
    found
}

fn every_file(folder: &Path, others: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let files = every_entry(folder, others).into_iter();
    files.map(rasp_grep::ignore::DirEntry::into_path).collect()
}

fn every_entry(folder: &Path, others: &BTreeSet<PathBuf>) -> Vec<rasp_grep::ignore::DirEntry> {
    let others = others.clone();
    let mut walk = rasp_grep::ignore::WalkBuilder::new(folder);
    _ = walk.hidden(false).ignore(false).filter_entry(move |entry| {
        let name = entry.file_name();
        entry.depth() == 0
            || name != ".git"
                && name != ".rasp"
                && name != "node_modules"
                && !others.contains(entry.path())
    });
    walk.found()
        .0
        .into_iter()
        .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
        .collect()
}

#[derive(Debug)]
struct Members {
    workspace: Workspace,
    folders: BTreeMap<PathBuf, usize>,
    names: BTreeMap<String, usize>,
    global_files: Vec<PathBuf>,
}

fn inside<'a>(
    folders: &'a BTreeMap<PathBuf, usize>,
    folder: &'a Path,
) -> impl Iterator<Item = (&'a PathBuf, usize)> {
    folders
        .range(folder.to_path_buf()..)
        .take_while(move |(path, _)| path.starts_with(folder))
        .map(|(path, index)| (path, *index))
}

impl Members {
    fn of(workspace: Workspace) -> Self {
        let packages = || workspace.packages.iter().enumerate();
        let files = global_files(&workspace.root).into_iter();
        Self {
            folders: packages()
                .map(|(index, package)| (workspace.abs(package), index))
                .collect(),
            names: packages()
                .map(|(index, package)| (package.name.clone(), index))
                .collect(),
            global_files: files.map(|(_, path)| path).collect(),
            workspace,
        }
    }

    fn owners_of(&self, folder: &Path) -> BTreeSet<usize> {
        let found: BTreeSet<usize> = inside(&self.folders, folder)
            .map(|(_, index)| index)
            .collect();
        if !found.is_empty() {
            return found;
        }
        folder
            .ancestors()
            .take_while(|above| *above != self.workspace.root)
            .find_map(|above| self.folders.get(above).copied())
            .into_iter()
            .collect()
    }

    fn with_what_they_need(&self, owners: &BTreeSet<usize>) -> Vec<Upstream> {
        let packages = &self.workspace.packages;
        let needs = owners.iter().filter_map(|index| packages.get(*index));
        let needs = needs
            .flat_map(|package| &package.dependencies)
            .filter_map(|name| self.names.get(name).copied());
        let all: BTreeSet<usize> = owners.iter().copied().chain(needs).collect();
        let folders = all.into_iter().filter_map(|index| packages.get(index));
        folders.map(|package| self.upstream(package)).collect()
    }

    fn upstream(&self, package: &Package) -> Upstream {
        let dir = self.workspace.abs(package);
        let nested = inside(&self.folders, &dir)
            .filter_map(|(path, _)| path.strip_prefix(&dir).ok())
            .filter(|inner| !inner.as_os_str().is_empty())
            .map(without)
            .collect();
        Upstream {
            dir,
            others: nested,
        }
    }

    fn named(&self, name: &str) -> Option<Upstream> {
        let package = self.workspace.packages.get(*self.names.get(name)?)?;
        Some(self.upstream(package))
    }
}

fn without(folder: &Path) -> String {
    let folder = folder.to_string_lossy().replace('\\', "/");
    format!("!{}/**", globset::escape(&folder))
}

type Loaded = Arc<Result<Members, String>>;

#[derive(Debug, Default)]
struct Memory {
    folders: BTreeMap<(PathBuf, Option<PathBuf>), Arc<Direct>>,
    json: BTreeMap<PathBuf, Option<Arc<Json>>>,
    toml: BTreeMap<PathBuf, Option<Arc<toml::Table>>>,
    takes_crates_from_elsewhere: BTreeMap<PathBuf, bool>,
    modules_of_go: BTreeMap<PathBuf, Arc<above::GoWorkspace>>,
    names: BTreeMap<PathBuf, Arc<Names>>,
    settings_of_scripts: BTreeMap<PathBuf, Arc<Mentions>>,
    real: HashMap<PathBuf, Option<PathBuf>>,
    texts: HashMap<PathBuf, Option<Arc<str>>>,
    made: HashMap<PathBuf, Arc<[String]>>,
    packages: HashMap<(PathBuf, PathBuf), PathBuf>,
    members_of_node: HashMap<PathBuf, Arc<[String]>>,
    expanded: BTreeMap<(PathBuf, String), Arc<[PathBuf]>>,
    tracked: BTreeMap<PathBuf, bool>,
}

#[derive(Debug, Default)]
pub(crate) struct Known {
    root: Option<PathBuf>,
    keeps_names: bool,
    workspaces: Mutex<BTreeMap<PathBuf, Option<Loaded>>>,
    names: Mutex<BTreeMap<PathBuf, Arc<Names>>>,
    memory: Mutex<Memory>,
}

fn locked<T, R>(held: &Mutex<T>, look: impl FnOnce(&mut T) -> R) -> R {
    look(&mut held.lock().unwrap_or_else(PoisonError::into_inner))
}

impl Known {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: real(root),
            ..Self::default()
        }
    }

    fn memory<T>(&self, look: impl FnOnce(&mut Memory) -> T) -> T {
        locked(&self.memory, look)
    }

    pub(crate) fn forget(&self) {
        self.memory(|memory| *memory = Memory::default());
    }

    fn real(&self, path: &Path) -> Option<PathBuf> {
        if !path.is_absolute() {
            return real(path);
        }
        if let Some(known) = self.memory(|memory| memory.real.get(path).cloned()) {
            return known;
        }
        let found = self.real_in_its_folder(path).or_else(|| real(path));
        drop(self.memory(|memory| memory.real.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn real_in_its_folder(&self, path: &Path) -> Option<PathBuf> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let folder = self.real(path.parent()?)?;
        let there = folder.join(path.file_name()?);
        let is_a_link = there.symlink_metadata().ok()?.is_symlink();
        (!is_a_link).then_some(there)
    }

    fn found_at(&self, folder: &Path, text: &str) -> Option<PathBuf> {
        self.real(&folder.join(text)).or_else(|| {
            let fixed = without_glob(text);
            (fixed != text)
                .then(|| self.real(&folder.join(fixed)))
                .flatten()
        })
    }

    fn text(&self, path: &Path) -> Option<Arc<str>> {
        if let Some(known) = self.memory(|memory| memory.texts.get(path).cloned()) {
            return known;
        }
        let found: Option<Arc<str>> = read(path).map(Arc::from);
        drop(self.memory(|memory| memory.texts.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn members_of_node(&self, folder: &Path) -> Arc<[String]> {
        let known = self.memory(|memory| memory.members_of_node.get(folder).cloned());
        known.unwrap_or_else(|| {
            let found: Arc<[String]> = manifests::members_of_node(folder).into();
            drop(self.memory(|memory| {
                let known = &mut memory.members_of_node;
                known.insert(folder.to_path_buf(), Arc::clone(&found))
            }));
            found
        })
    }

    fn place(&self, dir: PathBuf, mut others: Vec<String>, is_a_guess: bool) -> Place {
        let known = self.memory(|memory| memory.made.get(&dir).cloned());
        let made = known.unwrap_or_else(|| {
            let made: Arc<[String]> = made_in(&dir).into();
            drop(self.memory(|memory| memory.made.insert(dir.clone(), Arc::clone(&made))));
            made
        });
        let is_whole = others.is_empty();
        others.extend(made.iter().cloned());
        Place {
            dir,
            others,
            is_a_guess,
            is_whole,
        }
    }

    fn around(&self, dir: PathBuf, own: &Path, others: Vec<String>, is_a_guess: bool) -> Place {
        let mut place = self.place(dir, others, is_a_guess);
        place.others.push(without(own));
        place
    }

    fn package_of(&self, file: &Path, base: &Path) -> PathBuf {
        let key = (file.to_path_buf(), base.to_path_buf());
        if let Some(known) = self.memory(|memory| memory.packages.get(&key).cloned()) {
            return known;
        }
        let found = package_of(file, base);
        drop(self.memory(|memory| memory.packages.insert(key, found.clone())));
        found
    }

    fn names_in(&self, folder: &Path) -> Arc<Names> {
        if let Some(known) = self.memory(|memory| memory.names.get(folder).cloned()) {
            return known;
        }
        let before = locked(&self.names, |kept| kept.get(folder).cloned());
        let (names, may_be_kept) = Names::of(folder, before);
        if may_be_kept {
            drop(locked(&self.names, |kept| {
                kept.insert(folder.to_path_buf(), Arc::clone(&names))
            }));
        }
        drop(self.memory(|memory| {
            let known = &mut memory.names;
            known.insert(folder.to_path_buf(), Arc::clone(&names))
        }));
        names
    }

    fn settings_of_scripts(&self, path: &Path) -> Arc<Mentions> {
        let known = self.memory(|memory| memory.settings_of_scripts.get(path).cloned());
        if let Some(known) = known {
            return known;
        }
        let mut found = Mentions::at(&folder_of(path));
        found.is_outside = true;
        if let Some(text) = read(path) {
            manifests::read(Format::TypeScript, &text, &mut found);
        }
        let found = Arc::new(found);
        drop(self.memory(|memory| {
            let known = &mut memory.settings_of_scripts;
            known.insert(path.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn json(&self, path: &Path) -> Option<Arc<Json>> {
        if let Some(known) = self.memory(|memory| memory.json.get(path).cloned()) {
            return known;
        }
        let found = read(path).and_then(|text| crate::lenient_json::parse(&text));
        let found = found.map(Arc::new);
        drop(self.memory(|memory| memory.json.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn is_tracked(&self, path: &Path) -> bool {
        if let Some(known) = self.memory(|memory| memory.tracked.get(path).copied()) {
            return known;
        }
        let found = path.is_file() && crate::pipeline::secrets::is_tracked(path);
        _ = self.memory(|memory| memory.tracked.insert(path.to_path_buf(), found));
        found
    }

    fn toml(&self, path: &Path) -> Option<Arc<toml::Table>> {
        if let Some(known) = self.memory(|memory| memory.toml.get(path).cloned()) {
            return known;
        }
        let found = read(path).and_then(|text| text.parse().ok()).map(Arc::new);
        drop(self.memory(|memory| memory.toml.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn workspace_at(&self, folder: &Path) -> Option<Loaded> {
        if let Some(known) = locked(&self.workspaces, |known| known.get(folder).cloned()) {
            return known;
        }
        let loaded = detect::declares(folder).then(|| {
            let workspace = Workspace::rooted_at(folder.to_path_buf());
            let members = workspace.map(Members::of);
            Arc::new(members.map_err(|error| format!("{error:#}")))
        });
        drop(locked(&self.workspaces, |known| {
            known.insert(folder.to_path_buf(), loaded.clone())
        }));
        loaded
    }

    pub(crate) fn of(
        &self,
        dir: &Path,
        manifests: &[PathBuf],
        workspace: Option<&Path>,
    ) -> Arc<Direct> {
        if manifests.is_empty() {
            return Arc::default();
        }
        self.remembered(dir, workspace, || manifests.to_vec())
    }

    fn remembered(
        &self,
        dir: &Path,
        workspace: Option<&Path>,
        manifests: impl FnOnce() -> Vec<PathBuf>,
    ) -> Arc<Direct> {
        let key = (dir.to_path_buf(), workspace.map(Path::to_path_buf));
        if let Some(known) = self.memory(|memory| memory.folders.get(&key).cloned()) {
            return known;
        }
        let manifests = manifests();
        let found = if manifests.is_empty() {
            Arc::default()
        } else {
            Arc::new(self.look(dir, &manifests, workspace))
        };
        drop(self.memory(|memory| memory.folders.insert(key, Arc::clone(&found))));
        found
    }

    fn look(&self, dir: &Path, manifests: &[PathBuf], workspace: Option<&Path>) -> Direct {
        let Some(dir) = self.real(dir) else {
            return Direct::default();
        };
        let repository = dir
            .ancestors()
            .find(|folder| folder.join(".git").exists())
            .map(Path::to_path_buf);
        let project = || self.root.clone().filter(|root| dir.starts_with(root));
        let mut reader = Reader {
            known: self,
            top: repository.or_else(project),
            dir,
            workspace: workspace.and_then(|folder| self.real(folder)),
            found: Direct::default(),
            read: HashSet::new(),
            texts: Vec::new(),
            aliases: Vec::new(),
            properties: BTreeMap::new(),
            wanted_of_maven: BTreeSet::new(),
        };
        reader.look(manifests);
        reader.found
    }

    fn of_folder(
        &self,
        folder: &Path,
        workspace: Option<&Path>,
        others: &BTreeSet<PathBuf>,
    ) -> Arc<Direct> {
        let mut links = Vec::new();
        let direct = self.remembered(folder, workspace, || {
            let mut files = Vec::new();
            for entry in every_entry(folder, others) {
                let is_link = entry.file_type().is_some_and(|kind| kind.is_symlink());
                let path = entry.into_path();
                if is_link {
                    links.push(path.clone());
                }
                if is_manifest(&path.to_string_lossy()) {
                    files.push(path);
                }
            }
            files
        });
        if links.is_empty() {
            return direct;
        }
        let is_apart = |path: &PathBuf| {
            !path.starts_with(folder) && !folder.starts_with(path) && !is_installed(path, folder)
        };
        let mut direct = Direct::clone(&direct);
        for link in links {
            direct
                .named
                .extend(links_to(&link, folder).into_iter().filter(is_apart));
            direct.linked.extend(real(&link).filter(is_apart));
        }
        Arc::new(direct)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum User {
    Package(usize),
    Folder(PathBuf),
}

#[derive(Debug, Default)]
pub(crate) struct Users {
    packages: BTreeMap<PathBuf, usize>,
    of_paths: BTreeMap<PathBuf, BTreeSet<User>>,
    found: RefCell<BTreeMap<PathBuf, BTreeSet<usize>>>,
}

impl Users {
    pub(crate) fn of(workspace: &Workspace) -> Self {
        let root = real(&workspace.root).unwrap_or_else(|| workspace.root.clone());
        let known = Known {
            keeps_names: true,
            ..Known::new(&root)
        };
        let packages = workspace.packages.iter().enumerate();
        let mut found = Self {
            packages: packages
                .filter_map(|(index, package)| Some((real(&workspace.abs(package))?, index)))
                .collect(),
            ..Self::default()
        };
        let mut left = Vec::new();
        for (folder, index) in &found.packages {
            let others = inside(&found.packages, folder)
                .map(|(path, _)| path.clone())
                .filter(|path| path != folder)
                .collect();
            let direct = known.of_folder(folder, Some(&root), &others);
            left.push((User::Package(*index), direct));
        }
        let mut seen = BTreeSet::new();
        while let Some((user, direct)) = left.pop() {
            let places = || direct.places.iter().map(|place| &place.dir);
            for folder in places().chain(&direct.linked) {
                if folder.is_dir() && seen.insert(folder.clone()) {
                    let direct = known.of_folder(folder, None, &BTreeSet::new());
                    left.push((User::Folder(folder.clone()), direct));
                }
            }
            let others = direct.files.iter().chain(&direct.named);
            for path in places().chain(&direct.linked).chain(others) {
                let users = found.of_paths.entry(path.clone()).or_default();
                _ = users.insert(user.clone());
            }
        }
        found
    }

    fn of_path(&self, path: &Path) -> BTreeSet<usize> {
        if let Some(known) = self.found.borrow().get(path) {
            return known.clone();
        }
        let mut found = BTreeSet::new();
        let mut seen = BTreeSet::from([path]);
        let mut left = vec![path];
        while let Some(path) = left.pop() {
            for user in self.of_paths.get(path).into_iter().flatten() {
                match user {
                    User::Package(index) => _ = found.insert(*index),
                    User::Folder(folder) => {
                        if seen.insert(folder) {
                            left.push(folder);
                        }
                    }
                }
            }
        }
        let mut known = self.found.borrow_mut();
        drop(known.insert(path.to_path_buf(), found.clone()));
        found
    }

    pub(crate) fn of_file(&self, file: &Path, owner: Option<usize>) -> BTreeSet<usize> {
        let is_read_with = |path: &&Path| {
            let package = self.packages.get(*path);
            package.is_none() || package.copied() == owner
        };
        dunce::simplified(file)
            .ancestors()
            .filter(|path| self.of_paths.contains_key(*path))
            .filter(is_read_with)
            .flat_map(|path| self.of_path(path))
            .collect()
    }
}

#[derive(Debug)]
struct Reader<'a> {
    known: &'a Known,
    dir: PathBuf,
    top: Option<PathBuf>,
    workspace: Option<PathBuf>,
    found: Direct,
    read: HashSet<PathBuf>,
    texts: Vec<(PathBuf, String)>,
    aliases: Vec<Arc<Aliases>>,
    properties: BTreeMap<String, String>,
    wanted_of_maven: BTreeSet<String>,
}

fn folder_of(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(path);
    let is_bundle = parent
        .extension()
        .is_some_and(|end| end == "xcodeproj" || end == "xcworkspace")
        || parent.file_name().is_some_and(|name| name == ".cargo");
    parent
        .parent()
        .filter(|_| is_bundle)
        .unwrap_or(parent)
        .to_path_buf()
}

impl Reader<'_> {
    fn look(&mut self, manifests: &[PathBuf]) {
        for path in manifests {
            if let Some((path, text)) = self
                .known
                .real(path)
                .and_then(|path| Some((path.clone(), read(&path)?)))
            {
                self.texts.push((path, text));
            }
        }
        self.texts.sort_by_key(|(path, _)| {
            let is_shared = above::is_of_dot_net(path);
            (!is_shared, is_shared.then(|| path.components().count()))
        });
        if let Some(solution) = self.solution_of_dot_net() {
            drop(self.properties.insert("SolutionDir".to_owned(), solution));
        }
        for folder in self.folders_above() {
            let around = FOLDERS_OF_SETTINGS.iter().map(|name| folder.join(name));
            self.found.around.extend(around);
            _ = self.found.around.insert(folder);
        }
        self.look_above();
        let texts = std::mem::take(&mut self.texts);
        for (path, text) in &texts {
            self.manifest(path, text);
            if path.file_name() == Some(OsStr::new("pubspec.yaml")) {
                self.also(&path.with_file_name("pubspec_overrides.yaml"));
            }
        }
        self.texts = texts;
        self.follow_maven();
        self.follow_aliases();
    }

    fn also(&mut self, path: &Path) {
        if let Some(path) = self.known.real(path)
            && let Some(text) = self.known.text(&path)
        {
            _ = self.found.files.insert(path.clone());
            self.manifest(&path, &text);
        }
    }

    fn depth_of(&self, manifest: &Path) -> usize {
        folder_of(manifest)
            .strip_prefix(&self.dir)
            .map_or(0, |inside| inside.components().count())
    }

    fn manifest(&mut self, path: &Path, text: &str) {
        let Some(format) = manifests::format_of(&path.to_string_lossy()) else {
            return;
        };
        let may_be_left_out = format.needs_a_sign() && path.starts_with(&self.dir);
        if !may_be_left_out || format.may_lead_out(text, self.depth_of(path)) {
            self.read_as(format, path, text);
        }
    }

    fn read_as(&mut self, format: Format, path: &Path, text: &str) {
        if !self.read.insert(path.to_path_buf()) {
            return;
        }
        if matches!(format, Format::TypeScript) && !path.starts_with(&self.dir) {
            let found = self.known.settings_of_scripts(path);
            self.take(path, &found);
            return;
        }
        let depth = self.depth_of(path);
        let root = self.root_of_gradle(path, text);
        self.mentioned(path, |found| {
            found.depth = depth;
            found.root = root;
            manifests::read(format, text, found);
        });
        if matches!(format, Format::Node)
            && manifests::leads_out(text, depth)
            && let Some(patches) = manifests::patch_folder(text)
        {
            self.mentioned(path, |found| found.sure(&patches));
        }
    }

    fn mentioned(&mut self, path: &Path, look: impl FnOnce(&mut Mentions)) {
        let mut mentions = Mentions::at(&folder_of(path));
        mentions.is_outside = !path.starts_with(&self.dir);
        mentions.properties = std::mem::take(&mut self.properties);
        look(&mut mentions);
        self.properties = std::mem::take(&mut mentions.properties);
        self.take(path, &mentions);
    }

    fn take(&mut self, manifest: &Path, mentions: &Mentions) {
        let mut sure = BTreeSet::new();
        let mut doubts = false;
        let mut has_other = false;
        let (seen, named): (Vec<_>, Vec<_>) = mentions
            .all
            .iter()
            .partition(|mention| mention.way.is_seen());
        for mention in named.into_iter().chain(seen) {
            let mut is_found = false;
            for group in &mention.groups {
                if self.known.keeps_names && mention.way != Way::Seen {
                    self.keep_names(&mentions.folder, group);
                }
                let is_absolute = group.iter().any(|text| Path::new(text).is_absolute());
                is_found |= is_absolute;
                let first = self.first(&mentions.folder, group, mention.way);
                if mention.way != Way::Top {
                    self.keep_around(&mentions.folder, group, first.as_deref());
                }
                let Some(path) = first else {
                    continue;
                };
                is_found = true;
                if is_of_the_system(&path) || is_absolute && !self.is_near(&path) {
                    continue;
                }
                if mention.way == Way::Tracked && !self.known.is_tracked(&path) {
                    continue;
                }
                if mention.way.is_seen() {
                    has_other |= !sure.contains(&path)
                        && !path.starts_with(&self.dir)
                        && !self.dir.starts_with(&path);
                } else {
                    _ = sure.insert(path.clone());
                }
                self.count(&path, mention.way, manifest);
            }
            doubts |= mention.may_doubt && !is_found;
        }
        if doubts && !has_other {
            self.doubt(
                manifest,
                "names a folder in a way that cannot be worked out",
            );
        }
        if mentions.is_broken && manifest.starts_with(&self.dir) {
            self.doubt(manifest, "cannot be understood");
        }
        if !mentions.aliases.is_empty() {
            self.aliases.push(Arc::clone(&mentions.aliases));
        }
        for pattern in &mentions.patterns {
            self.follow_pattern(&mentions.folder, pattern);
        }
        for name in &mentions.packages {
            self.package_above(name);
        }
        let wanted = mentions.wanted_of_maven.iter().cloned();
        self.wanted_of_maven.extend(wanted);
        self.follow_composer(manifest, &mentions.folder, &mentions.composer);
    }

    fn keep_around(&mut self, folder: &Path, texts: &[String], first: Option<&Path>) {
        for text in texts {
            let start = without_glob(text);
            let path = as_written(folder, start);
            if start == text && first == Some(path.as_path()) {
                return;
            }
            if !path.starts_with(&self.dir) {
                _ = self.found.around.insert(path);
            }
        }
    }

    fn keep_names(&mut self, folder: &Path, texts: &[String]) {
        let top = self.top.as_deref().unwrap_or(&self.dir);
        for text in texts {
            let path = crate::engine::without_parents(&folder.join(without_glob(text)));
            if path.starts_with(&self.dir) || self.dir.starts_with(&path) {
                continue;
            }
            self.found.named.extend(links_to(&path, top));
            if !path.exists() {
                _ = self.found.named.insert(path);
            }
        }
    }

    fn doubt(&mut self, manifest: &Path, why: &str) {
        if manifest.starts_with(&self.dir) && folder_of(manifest) != self.dir {
            return;
        }
        let base = self.top.as_deref().unwrap_or(&self.dir);
        let name = manifest
            .strip_prefix(base)
            .unwrap_or(manifest)
            .to_string_lossy()
            .replace('\\', "/");
        _ = self.found.doubt.get_or_insert_with(|| {
            format!("{name} {why}, so what the package is built from is not known")
        });
    }

    fn is_near(&self, path: &Path) -> bool {
        let top = self.top.as_deref().unwrap_or(&self.dir);
        let around = top.parent().filter(|around| around.parent().is_some());
        let is_beside = |around: &Path| path != around && path.starts_with(around);
        path.starts_with(top) || around.is_some_and(is_beside)
    }

    fn first(&self, folder: &Path, texts: &[String], way: Way) -> Option<PathBuf> {
        if way == Way::Top {
            let top = self.top.as_deref().unwrap_or(folder);
            let folders = folder.ancestors().take_while(|at| at.starts_with(top));
            return texts.iter().find_map(|text| {
                folders
                    .clone()
                    .find_map(|folder| self.known.found_at(folder, text))
            });
        }
        let is_above = |path: &PathBuf| self.dir.starts_with(path) && *path != self.dir;
        let all = texts
            .iter()
            .filter_map(|text| self.known.found_at(folder, text));
        let mut above = None;
        for path in all {
            if !is_above(&path) {
                return Some(path);
            }
            above = above.or(Some(path));
        }
        above
    }

    fn count(&mut self, path: &Path, way: Way, manifest: &Path) {
        if is_installed(path, &self.dir) {
            return;
        }
        if path.is_dir() {
            self.folder(path, way, manifest);
            return;
        }
        if way == Way::Project
            && let Some(folder) = path.parent()
        {
            self.folder(folder, way, manifest);
            return;
        }
        if path.starts_with(&self.dir) {
            return;
        }
        _ = self.found.files.insert(path.to_path_buf());
        self.is_named_by(path, manifest);
        let of_the_manifest = || {
            manifests::format_of(&manifest.to_string_lossy())
                .filter(|format| format.names_its_own_kind())
        };
        let format = manifests::format_of(&path.to_string_lossy()).or_else(of_the_manifest);
        let text = match format {
            Some(Format::TypeScript) => Some(String::new()),
            _ => read(path),
        };
        if let Some((format, text)) = format.zip(text) {
            self.read_as(format, path, &text);
        }
    }

    fn folder(&mut self, path: &Path, way: Way, manifest: &Path) {
        if path.starts_with(&self.dir) || way == Way::Seen && is_made(path) {
            return;
        }
        let dir = path.to_path_buf();
        let place = if let Ok(own) = self.dir.strip_prefix(path) {
            if way == Way::Seen {
                return;
            }
            let holds_no_package = || {
                let is_of_node = manifest
                    .file_name()
                    .is_some_and(|name| name == "package.json" || name == "pnpm-workspace.yaml");
                is_of_node && !path.join("package.json").is_file()
            };
            if holds_no_package() {
                return;
            }
            let is_near = self.top.as_deref().is_some_and(|top| path.starts_with(top));
            let has_the_same = manifest
                .file_name()
                .is_some_and(|name| path.join(name).is_file());
            if !is_near && !has_the_same {
                self.doubt(manifest, "names a folder above the repository");
                return;
            }
            self.known.around(dir, own, Vec::new(), false)
        } else {
            self.known.place(dir, Vec::new(), way == Way::Seen)
        };
        self.is_named_by(path, manifest);
        _ = self.found.places.insert(place);
    }

    fn follow_pattern(&mut self, folder: &Path, pattern: &str) {
        let is_above = |path: &PathBuf| {
            let top = self.top.as_deref();
            *path != self.dir
                && self.dir.starts_with(path)
                && top.is_some_and(|top| path.starts_with(top))
        };
        let start = self.known.real(&folder.join(without_glob(pattern)));
        if !start.is_some_and(|path| is_above(&path)) {
            return;
        }
        let parts: Vec<&str> = pattern.split('/').collect();
        let (start, last) = parts
            .iter()
            .position(|part| *part == "**")
            .and_then(|at| parts.get(..at))
            .map_or_else(
                || match parts.split_last() {
                    Some((last, start)) if last.contains(['*', '?']) => (start, Some(*last)),
                    _ => (parts.as_slice(), None),
                },
                |start| (start, None),
            );
        let names = last.and_then(|last| globset::Glob::new(last).ok());
        let names = names.map(|names| names.compile_matcher());
        for path in &*self.known.expanded(folder, &start.join("/")) {
            let Some(path) = self
                .known
                .real(path)
                .filter(|path| path.is_dir() && !is_made(path))
            else {
                continue;
            };
            if path.starts_with(&self.dir) || is_installed(&path, &self.dir) {
                continue;
            }
            if let Some(names) = &names {
                let inner = rasp_write::folder_if_allowed(&path).into_iter();
                let files = inner.map(|entry| entry.path()).filter(|path| {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    !name.starts_with('.') && names.is_match(name.as_ref())
                });
                self.found.files.extend(files.filter(|path| path.is_file()));
                continue;
            }
            let place = match self.dir.strip_prefix(&path) {
                Ok(own) => self.known.around(path.clone(), own, Vec::new(), true),
                Err(_) => self.known.place(path, Vec::new(), true),
            };
            _ = self.found.places.insert(place);
        }
    }

    fn is_named_by(&mut self, path: &Path, manifest: &Path) {
        let names = self.found.named_by.entry(path.to_path_buf());
        _ = names.or_insert_with(|| manifest.to_path_buf());
    }

    fn upstream(&mut self, upstream: &Upstream) {
        let Some(dir) = self
            .known
            .real(&upstream.dir)
            .filter(|dir| !dir.starts_with(&self.dir))
        else {
            return;
        };
        let others = upstream.others.clone();
        let place = match self.dir.strip_prefix(&dir) {
            Ok(own) => self.known.around(dir.clone(), own, others, true),
            Err(_) => self.known.place(dir, others, true),
        };
        _ = self.found.places.insert(place);
    }

    fn follow_aliases(&mut self) {
        for aliases in std::mem::take(&mut self.aliases) {
            let has_its_own = |folder: &Path| {
                let mut names = aliases.sources.settings().iter();
                names.any(|name| folder.join(name).is_file())
            };
            let mut seen = BTreeSet::from([self.dir.clone()]);
            let mut left = vec![self.dir.clone()];
            while let Some(folder) = left.pop() {
                let names = self.known.names_in(&folder);
                let used = aliases.used_by(&names).into_iter();
                let used = used.map(|target| {
                    let target = target.to_string_lossy();
                    self.known.found_at(Path::new(""), &target)
                });
                let filled: Vec<Option<PathBuf>> = aliases
                    .filled_by(&names)
                    .iter()
                    .flat_map(|filled| self.filled(filled))
                    .map(Some)
                    .collect();
                let based = aliases.below_the_bases(&names).into_iter().map(Some);
                for found in used.chain(filled).chain(based) {
                    let Some(dir) = found.and_then(|target| self.use_alias(&target)) else {
                        continue;
                    };
                    if !has_its_own(&dir) && seen.insert(dir.clone()) {
                        left.push(dir);
                    }
                }
            }
        }
    }

    fn filled(&mut self, filled: &Filled<'_>) -> Vec<PathBuf> {
        let Filled { path, start, any } = filled;
        let mut paths = path.ancestors().take(2);
        if let Some(found) = paths.find_map(|path| self.known.real(path)) {
            return vec![found];
        }
        let start = crate::engine::without_parents(Path::new(start));
        let missing = crate::engine::without_parents(path);
        let missing = missing.ancestors().take_while(|at| at.starts_with(&start));
        let outside = missing.filter(|at| !at.starts_with(&self.dir));
        self.found.around.extend(outside.map(Path::to_path_buf));
        if self.known.keeps_names {
            self.keep_names(&self.dir.clone(), &[path.to_string_lossy().into_owned()]);
        }
        let Some(start) = self.known.real(&start) else {
            return Vec::new();
        };
        if let Some(any) = any.as_deref().filter(|_| self.dir.starts_with(&start)) {
            let all = self.known.expanded(&start, any);
            return all
                .iter()
                .filter_map(|path| self.known.real(path))
                .collect();
        }
        self.count(&start, Way::Seen, &self.dir.join("tsconfig.json"));
        Vec::new()
    }

    fn use_alias(&mut self, target: &Path) -> Option<PathBuf> {
        let is_own = target.starts_with(&self.dir) || self.dir.starts_with(target);
        if is_own || is_installed(target, &self.dir) {
            return None;
        }
        let base = self.top.as_deref().unwrap_or(&self.dir);
        let dir = self.known.package_of(target, base);
        if !self.dir.starts_with(&dir) {
            let place = self.known.place(dir.clone(), Vec::new(), false);
            _ = self.found.places.insert(place);
            return Some(dir);
        }
        if target.is_file() {
            _ = self.found.files.insert(target.to_path_buf());
        }
        None
    }
}
