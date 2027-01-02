mod above;
mod code;
pub(crate) mod commands;
mod manifests;
mod names;
pub(crate) mod ways;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_json::Value as Json;

pub(crate) use self::above::is_of_tests;
use self::manifests::Format;
use self::names::Names;
use super::{Upstream, Workspace, detect, global_files};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    Sure,
    Project,
    Top,
    Seen,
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
    lengths: BTreeSet<usize>,
    sources: Sources,
}

impl Aliases {
    fn add(&mut self, needle: &str, target: PathBuf) {
        _ = self.lengths.insert(needle.len());
        let targets = self.targets.entry(needle.to_owned()).or_default();
        _ = targets.insert(target);
    }

    fn filled<'t>(target: &'t Path, rest: &str) -> Option<Cow<'t, Path>> {
        let parts = target.to_str().and_then(|text| text.split_once('*'));
        let Some((before, after)) = parts.filter(|(_, after)| after.contains('/')) else {
            return Some(Cow::Borrowed(target));
        };
        let leads_up = rest.split('/').any(|part| part == "..");
        (!leads_up).then(|| Cow::Owned(PathBuf::from(format!("{before}{rest}{after}"))))
    }

    fn used_by(&self, names: &Names) -> BTreeSet<Cow<'_, Path>> {
        let starts = names.of_kind(self.sources).flat_map(|name| {
            let lengths = self.lengths.iter();
            lengths.filter_map(|length| {
                let (start, rest) = name.split_at_checked(*length)?;
                let is_whole = rest.is_empty() || rest.starts_with('/');
                (self.sources == Sources::Scripts || is_whole).then_some((start, rest))
            })
        });
        let found = starts.filter_map(|(start, rest)| Some((self.targets.get(start)?, rest)));
        found
            .flat_map(|(targets, rest)| {
                let targets = targets.iter();
                targets.filter_map(move |target| Self::filled(target, rest))
            })
            .collect()
    }
}

#[derive(Debug, Default)]
struct Mentions {
    folder: PathBuf,
    dir: PathBuf,
    all: Vec<Mention>,
    aliases: Arc<Aliases>,
    composer: Vec<String>,
    extended: Vec<String>,
    inherited: Vec<String>,
    wanted_of_maven: BTreeSet<String>,
    properties: BTreeMap<String, String>,
    is_broken: bool,
    is_outside: bool,
    depth: usize,
}

fn build_of_gradle(folder: &Path) -> Option<String> {
    let names = ["settings.gradle.kts", "settings.gradle"];
    let mut above = folder.ancestors();
    let levels = above.position(|at| names.iter().any(|name| at.join(name).is_file()))?;
    Some(if levels == 0 {
        ".".to_owned()
    } else {
        vec![".."; levels].join("/")
    })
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

    fn alias(&mut self, alias: &str, path: &str) {
        let target = self.folder.join(path);
        Arc::make_mut(&mut self.aliases).add(alias, target);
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
    pub(crate) why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Why {
    Named,
    Member,
    Seen,
    List,
}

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

impl Place {
    fn new(dir: PathBuf, mut others: Vec<String>, why: Why) -> Self {
        others.extend(made_in(&dir));
        Self { dir, others, why }
    }

    const fn list(dir: PathBuf, files: Vec<String>) -> Self {
        Self {
            dir,
            others: files,
            why: Why::List,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Direct {
    pub(crate) places: BTreeSet<Place>,
    pub(crate) files: BTreeSet<PathBuf>,
    pub(crate) doubt: Option<String>,
}

pub(crate) fn is_manifest(name: &str) -> bool {
    manifests::format_of(name).is_some()
}

pub(crate) fn manifests_among(files: &[(String, PathBuf)]) -> Vec<PathBuf> {
    let all = files.iter().filter(|(name, _)| is_manifest(name));
    let mut found: Vec<PathBuf> = all.map(|(_, path)| path.clone()).collect();
    let is_a_package = files
        .iter()
        .any(|(name, _)| !name.contains('/') && is_manifest(name));
    if !is_a_package {
        let mut known = BTreeSet::new();
        for (name, path) in files {
            let language = manifests::language_of(name);
            if language.is_some_and(|language| known.insert(language)) {
                found.push(path.clone());
            }
        }
    }
    found
}

fn read(path: &Path) -> Option<String> {
    rasp_write::own_text(path)
}

fn real(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

fn in_its_folder(path: &Path) -> Option<PathBuf> {
    if path.is_symlink()
        && path.is_file()
        && let Some(name) = path.file_name()
    {
        return Some(real(path.parent()?)?.join(name));
    }
    real(path)
}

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

fn found_at(folder: &Path, text: &str) -> Option<PathBuf> {
    in_its_folder(&folder.join(text)).or_else(|| {
        let fixed = without_glob(text);
        (fixed != text).then(|| real(&folder.join(fixed))).flatten()
    })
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

const AT_A_TOP: [&str; 39] = [
    ".editorconfig",
    ".globalconfig",
    "analysis_options.yaml",
    "conftest.py",
    "lombok.config",
    "pytest.ini",
    ".cargo/config.toml",
    ".cargo/config",
    "Cargo.toml",
    "Directory.Build.props",
    "Directory.Build.rsp",
    "Directory.Build.targets",
    "Directory.Packages.props",
    "Gemfile",
    "NuGet.config",
    "build.gradle",
    "build.gradle.kts",
    "bun.lock",
    "bun.lockb",
    "composer.json",
    "global.json",
    "go.mod",
    "go.work",
    "gradle/libs.versions.toml",
    "lerna.json",
    "nuget.config",
    "nx.json",
    "package.json",
    "pnpm-workspace.yaml",
    "pom.xml",
    "pubspec.yaml",
    "pyproject.toml",
    "rasp.toml",
    "rush.json",
    "rust-toolchain",
    "rust-toolchain.toml",
    "settings.gradle",
    "settings.gradle.kts",
    "tsconfig.base.json",
];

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

fn every_file(folder: &Path, others: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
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
        .map(rasp_grep::ignore::DirEntry::into_path)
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
        folders
            .map(|package| {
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
            })
            .collect()
    }
}

fn without(folder: &Path) -> String {
    let folder = folder.to_string_lossy().replace('\\', "/");
    format!("!{}/**", globset::escape(&folder))
}

type Loaded = Arc<Result<Members, String>>;

#[derive(Debug, Clone)]
struct Remembered {
    manifests: Vec<PathBuf>,
    ways: BTreeSet<String>,
    direct: Arc<Direct>,
}

#[derive(Debug, Default)]
struct Memory {
    folders: BTreeMap<(PathBuf, Option<PathBuf>), Remembered>,
    json: BTreeMap<PathBuf, Option<Arc<Json>>>,
    toml: BTreeMap<PathBuf, Option<Arc<toml::Table>>>,
    takes_crates_from_elsewhere: BTreeMap<PathBuf, bool>,
    modules_of_go: BTreeMap<PathBuf, Arc<above::GoWorkspace>>,
    names: BTreeMap<PathBuf, Arc<Names>>,
    settings_of_scripts: BTreeMap<PathBuf, Arc<Mentions>>,
    tops: BTreeMap<PathBuf, Option<PathBuf>>,
    texts: BTreeMap<PathBuf, Option<Arc<str>>>,
    settings_in: BTreeMap<PathBuf, Arc<[String]>>,
    plugins_of_gradle: BTreeMap<PathBuf, Arc<[(String, String)]>>,
    packages_of_go: BTreeMap<PathBuf, Arc<above::PackageOfGo>>,
    gems_in: BTreeMap<PathBuf, Arc<BTreeMap<String, PathBuf>>>,
    manifests_of_crates: BTreeMap<PathBuf, Arc<[String]>>,
    left_aside: BTreeMap<PathBuf, Arc<[String]>>,
}

#[derive(Debug, Default)]
pub(crate) struct Known {
    root: Option<PathBuf>,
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

    fn top_without_git(&self, dir: &Path) -> Option<PathBuf> {
        let start = dir.parent()?;
        if let Some(known) = self.memory(|memory| memory.tops.get(start).cloned()) {
            return known;
        }
        let is_a_top = |folder: &&Path| AT_A_TOP.iter().any(|name| folder.join(name).is_file());
        let found = start
            .ancestors()
            .take_while(|folder| !is_of_the_system(folder))
            .filter(is_a_top)
            .last()
            .map(Path::to_path_buf);
        drop(self.memory(|memory| memory.tops.insert(start.to_path_buf(), found.clone())));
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
        (manifests, ways): (&[PathBuf], BTreeSet<String>),
        workspace: Option<&Path>,
    ) -> Arc<Direct> {
        if manifests.is_empty() && ways.is_empty() {
            return Arc::default();
        }
        let key = (dir.to_path_buf(), workspace.map(Path::to_path_buf));
        let known = self.memory(|memory| {
            let known = memory.folders.get(&key);
            let known = known.filter(|known| known.manifests == manifests && known.ways == ways);
            known.map(|known| Arc::clone(&known.direct))
        });
        if let Some(known) = known {
            return known;
        }
        let direct = Arc::new(self.look(dir, (manifests, &ways), workspace));
        let found = Remembered {
            manifests: manifests.to_vec(),
            ways,
            direct: Arc::clone(&direct),
        };
        drop(self.memory(|memory| memory.folders.insert(key, found)));
        direct
    }

    fn look(
        &self,
        dir: &Path,
        (manifests, ways): (&[PathBuf], &BTreeSet<String>),
        workspace: Option<&Path>,
    ) -> Direct {
        let Some(dir) = real(dir) else {
            return Direct::default();
        };
        let repository = dir
            .ancestors()
            .find(|folder| folder.join(".git").exists())
            .map(Path::to_path_buf);
        let project = || self.root.clone().filter(|root| dir.starts_with(root));
        let top = repository.or_else(|| {
            let found = self.top_without_git(&dir).into_iter().chain(project());
            found.min_by_key(|top| top.as_os_str().len())
        });
        let mut reader = Reader {
            known: self,
            top,
            dir,
            workspace: workspace.and_then(real),
            found: Direct::default(),
            read: HashSet::new(),
            texts: Vec::new(),
            searched: Vec::new(),
            chooses_its_sources: false,
            aliases: Vec::new(),
            properties: BTreeMap::new(),
            wanted_of_maven: BTreeSet::new(),
        };
        reader.look(manifests);
        reader.follow_ways(ways);
        reader.found
    }

    fn of_folder(
        &self,
        folder: &Path,
        workspace: Option<&Path>,
        others: &BTreeSet<PathBuf>,
    ) -> Arc<Direct> {
        let mut files = every_file(folder, others);
        files.retain(|path| is_manifest(&path.to_string_lossy()));
        self.of(folder, (&files, BTreeSet::new()), workspace)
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
        let known = Known::new(&root);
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
            for place in &direct.places {
                if seen.insert(place.dir.clone()) {
                    let direct = known.of_folder(&place.dir, None, &BTreeSet::new());
                    left.push((User::Folder(place.dir.clone()), direct));
                }
            }
            let places = direct.places.iter().map(|place| &place.dir);
            for path in places.chain(&direct.files) {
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
    searched: Vec<PathBuf>,
    chooses_its_sources: bool,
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
            if let Some((path, text)) =
                in_its_folder(path).and_then(|path| Some((path.clone(), read(&path)?)))
            {
                self.texts.push((path, text));
            }
        }
        self.texts.sort_by_key(|(path, _)| {
            let is_shared = above::is_of_dot_net(path);
            (!is_shared, is_shared.then(|| path.components().count()))
        });
        let of_dot_net = self.texts.iter().filter(|(path, _)| {
            let format = manifests::format_of(&path.to_string_lossy());
            matches!(format, Some(Format::DotNet))
        });
        let texts = of_dot_net.map(|(_, text)| text.as_str());
        manifests::plain_properties(texts, &mut self.properties);
        if let Some(solution) = self.solution_of_dot_net() {
            drop(self.properties.insert("solutiondir".to_owned(), solution));
        }
        self.look_above();
        self.chooses_its_sources = self.chooses_sources();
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
        if let Some(path) = real(path)
            && let Some(text) = read(&path)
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
        let may_lead_out = || {
            manifests::leads_out(text, self.depth_of(path))
                || matches!(format, Format::TypeScript) && manifests::extends_a_package(text)
        };
        if !may_be_left_out || may_lead_out() {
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
        self.mentioned(path, |found| {
            found.depth = depth;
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
        mentions.dir.clone_from(&self.dir);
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
            .partition(|mention| mention.way == Way::Seen);
        for mention in named.into_iter().chain(seen) {
            let mut is_found = false;
            for group in &mention.groups {
                let is_absolute = group.iter().any(|text| Path::new(text).is_absolute());
                is_found |= is_absolute;
                let Some(path) = self.first(&mentions.folder, group, mention.way) else {
                    continue;
                };
                is_found = true;
                if mention.way == Way::Seen && self.dir.starts_with(&path) {
                    self.each_of(&mentions.folder, group, manifest);
                    continue;
                }
                if is_of_the_system(&path) || is_absolute && !self.is_near(&path) {
                    continue;
                }
                if mention.way == Way::Seen {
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
        if !mentions.aliases.targets.is_empty() {
            self.aliases.push(Arc::clone(&mentions.aliases));
        }
        let wanted = mentions.wanted_of_maven.iter().cloned();
        self.wanted_of_maven.extend(wanted);
        self.follow_composer(manifest, &mentions.folder, &mentions.composer);
        self.packages_extended(mentions.extended.iter().map(String::as_str));
        if !self.chooses_its_sources {
            self.inherit(manifest, mentions);
        }
    }

    fn inherit(&mut self, manifest: &Path, mentions: &Mentions) {
        if !mentions.inherited.is_empty() {
            let mut inherited = Mentions::at(&mentions.folder);
            inherited.is_outside = true;
            for path in &mentions.inherited {
                let is_open = path.starts_with(['.', '/', '$']);
                let path = if is_open {
                    path.clone()
                } else {
                    format!("./{path}")
                };
                manifests::script(&path, &mut inherited);
            }
            self.take(manifest, &inherited);
        }
    }

    fn chooses_sources(&self) -> bool {
        let own = self
            .own("tsconfig.json")
            .or_else(|| self.own("jsconfig.json"));
        let own = own.and_then(crate::lenient_json::parse);
        own.is_some_and(|own| own.get("include").is_some() || own.get("files").is_some())
    }

    fn each_of(&mut self, folder: &Path, texts: &[String], manifest: &Path) {
        for text in texts {
            let mut parts: Vec<&str> = text.split('/').collect();
            while parts.last().is_some_and(|part| part.contains('*')) {
                _ = parts.pop();
            }
            let is_spread = parts.iter().any(|part| part.contains('*'));
            if !is_spread || parts.contains(&"**") {
                continue;
            }
            for path in above::expanded(folder, &parts.join("/")) {
                let found = real(&path).filter(|path| !self.dir.starts_with(path));
                if let Some(path) = found.filter(|path| self.is_near(path)) {
                    self.count(&path, Way::Seen, manifest);
                }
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
            let of_tuist =
                |at: &&Path| at.join("Tuist").is_dir() || at.join("Tuist.swift").is_file();
            let top = self.top.as_deref();
            let top = top.or_else(|| folder.ancestors().find(of_tuist));
            let top = top.unwrap_or(folder);
            let folders = folder.ancestors().take_while(|at| at.starts_with(top));
            return texts
                .iter()
                .find_map(|text| folders.clone().find_map(|folder| found_at(folder, text)));
        }
        let is_above = |path: &PathBuf| self.dir.starts_with(path) && *path != self.dir;
        let all = texts.iter().filter_map(|text| found_at(folder, text));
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
        let mut others = Vec::new();
        if let Ok(own) = self.dir.strip_prefix(path) {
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
            others.push(without(own));
        }
        let why = if way == Way::Seen {
            Why::Seen
        } else {
            Why::Named
        };
        _ = self
            .found
            .places
            .insert(Place::new(path.to_path_buf(), others, why));
    }

    fn upstream(&mut self, upstream: &Upstream) {
        let Some(dir) = real(&upstream.dir).filter(|dir| !dir.starts_with(&self.dir)) else {
            return;
        };
        let mut others = upstream.others.clone();
        if let Ok(own) = self.dir.strip_prefix(&dir) {
            others.push(without(own));
        }
        _ = self
            .found
            .places
            .insert(Place::new(dir, others, Why::Member));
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
                for target in aliases.used_by(&names) {
                    let found = found_at(Path::new(""), &target.to_string_lossy());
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

    fn package_around(&self, target: &Path) -> Option<PathBuf> {
        let base = self.top.as_deref().unwrap_or(&self.dir);
        let start = if target.is_dir() {
            target
        } else {
            target.parent()?
        };
        start
            .ancestors()
            .take_while(|folder| *folder != base && folder.starts_with(base))
            .take_while(|folder| !self.dir.starts_with(folder))
            .find(|folder| holds_a_package(folder))
            .map(Path::to_path_buf)
    }

    fn whole(&mut self, folder: &Path) {
        let top = self.top.as_deref().unwrap_or(&self.dir);
        let found = real(folder).filter(|folder| folder.starts_with(top));
        let Some(folder) = found.filter(|folder| !is_of_the_system(folder)) else {
            return;
        };
        if let Ok(own) = self.dir.strip_prefix(&folder)
            && !own.as_os_str().is_empty()
        {
            let others = vec![without(own)];
            _ = self
                .found
                .places
                .insert(Place::new(folder, others, Why::Seen));
        }
    }

    fn whole_workspace(&mut self) {
        const SIGNS: [&str; 7] = [
            "go.work",
            "lerna.json",
            "nx.json",
            "rush.json",
            "settings.gradle",
            "settings.gradle.kts",
            "turbo.json",
        ];
        let is_one = |folder: &Path| {
            detect::declares(folder) || SIGNS.iter().any(|name| folder.join(name).is_file())
        };
        if is_one(&self.dir) {
            return;
        }
        let above = self.folders_above();
        let found = above.iter().find(|folder| is_one(folder));
        if let Some(folder) = found.or_else(|| above.last()) {
            self.whole(folder);
        }
    }

    fn package_by_name(&mut self, name: &str) {
        let of_node = self
            .own("package.json")
            .and_then(crate::lenient_json::parse);
        let of_node = of_node.as_ref().and_then(|json| json.get("name")?.as_str());
        let of_cargo = self.own("Cargo.toml");
        let of_cargo = of_cargo.and_then(|text| text.parse::<toml::Table>().ok());
        let of_cargo = of_cargo
            .as_ref()
            .and_then(|table| table.get("package")?.get("name")?.as_str());
        if of_node == Some(name) || of_cargo == Some(name) {
            return;
        }
        let found = self.folders_above().into_iter().find_map(|folder| {
            let loaded = self.known.workspace_at(&folder)?;
            let members = loaded.as_ref().as_ref().ok()?;
            let index = members.names.get(name)?;
            Some(members.with_what_they_need(&BTreeSet::from([*index])))
        });
        let Some(found) = found else {
            self.whole_workspace();
            return;
        };
        for upstream in found {
            self.upstream(&upstream);
        }
    }

    fn inside(&mut self, path: &Path) {
        let Some(path) = real(path).filter(|path| path.starts_with(&self.dir)) else {
            return;
        };
        if path.is_file() {
            _ = self.found.files.insert(path);
        } else if path != self.dir {
            let place = Place::new(path, Vec::new(), Why::Seen);
            _ = self.found.places.insert(place);
        }
    }

    fn follow_ways(&mut self, ways: &BTreeSet<String>) {
        let mut seen = BTreeSet::new();
        let mut left: Vec<(PathBuf, String, bool)> = Vec::new();
        for way in ways {
            if way == commands::WHOLE {
                self.whole_workspace();
            } else if let Some(name) = way.strip_prefix(commands::PACKAGE) {
                self.package_by_name(name);
            } else if way.ends_with("..") {
                self.whole(&self.dir.join(way));
            } else if let Some(inner) = way.strip_prefix("./") {
                self.inside(&self.dir.join(inner));
            } else {
                left.push((self.dir.clone(), way.clone(), false));
            }
        }
        for path in std::mem::take(&mut self.searched) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            left.push((folder_of(&path), name.into_owned(), true));
        }
        while let Some((folder, way, is_of_settings)) = left.pop() {
            let text = without_glob(&way);
            if is_of_settings && text != way {
                continue;
            }
            let path = folder.join(text);
            if !path.is_file() {
                let mut endings = ways::other_names(text);
                left.extend(
                    endings
                        .find(|name| folder.join(name).is_file())
                        .map(|name| (folder.clone(), name, is_of_settings)),
                );
            }
            let Some(target) = real(&path) else {
                continue;
            };
            if !seen.insert(target.clone())
                || target.starts_with(&self.dir)
                || self.dir.starts_with(&target)
                || is_installed(&target, &self.dir)
                || is_of_the_system(&target)
                || !self.is_near(&target)
            {
                continue;
            }
            let is_a_folder = target.is_dir();
            let chooses_files = !is_a_folder
                && !is_of_settings
                && manifests::format_of(&target.to_string_lossy())
                    .is_some_and(Format::chooses_the_files_around);
            if chooses_files && let Some(around) = target.parent() {
                let place = Place::new(around.to_path_buf(), Vec::new(), Why::Seen);
                if self.dir.starts_with(around) {
                    self.whole(around);
                } else {
                    _ = self.found.places.insert(place);
                }
                continue;
            }
            let package = self.package_around(&target);
            if let Some(package) = package.filter(|_| is_a_folder || !is_of_settings) {
                let place = Place::new(package, Vec::new(), Why::Seen);
                _ = self.found.places.insert(place);
            } else if is_a_folder && !is_made(&target) {
                let place = Place::new(target, Vec::new(), Why::Seen);
                _ = self.found.places.insert(place);
            } else if !is_of_settings
                && let Some(folder) = ways::folder_of_headers(&target)
                && !self.dir.starts_with(folder)
            {
                let place = Place::new(folder.to_path_buf(), Vec::new(), Why::Seen);
                _ = self.found.places.insert(place);
            } else if !is_a_folder {
                let text = rasp_write::read(&target).unwrap_or_default();
                let name = target.file_name().unwrap_or_default().to_string_lossy();
                let format = manifests::format_of(&target.to_string_lossy());
                if let Some(format) = format.filter(|_| !is_of_settings) {
                    self.read_as(format, &target, &String::from_utf8_lossy(&text));
                }
                let packages = ways::packages_named_by(&name, &text);
                self.packages_extended(packages.into_iter());
                let folder = folder_of(&target);
                let of_rubocop = (name == ".rubocop.yml")
                    .then(|| ways::inherited_by_rubocop(&String::from_utf8_lossy(&text)));
                let more = ways::named_by(&name, &text).into_iter();
                let more = more.chain(of_rubocop.into_iter().flatten());
                left.extend(more.map(|way| (folder.clone(), way, is_of_settings)));
                _ = self.found.files.insert(target);
            }
        }
    }

    fn use_alias(&mut self, target: &Path) -> Option<PathBuf> {
        let is_own = target.starts_with(&self.dir) || self.dir.starts_with(target);
        if is_own || is_installed(target, &self.dir) {
            return None;
        }
        let base = self.top.as_deref().unwrap_or(&self.dir);
        let dir = package_of(target, base);
        if !self.dir.starts_with(&dir) {
            let place = Place::new(dir.clone(), Vec::new(), Why::Named);
            _ = self.found.places.insert(place);
            return Some(dir);
        }
        if target.is_file() {
            _ = self.found.files.insert(target.to_path_buf());
        }
        None
    }
}
