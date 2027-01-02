mod above;
mod code;
mod manifests;
mod names;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use self::manifests::Format;
use self::names::Names;
use super::{Upstream, Workspace};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sources {
    Scripts,
    Go,
}

#[derive(Debug)]
struct Alias {
    needle: String,
    target: PathBuf,
    sources: Sources,
}

impl Alias {
    fn has_star(&self) -> bool {
        let text = self.target.to_string_lossy();
        self.sources == Sources::Scripts
            && !self.needle.is_empty()
            && text.contains('*')
            && !text.ends_with("/*")
    }
}

#[derive(Debug, Default)]
struct Mentions {
    folder: PathBuf,
    all: Vec<Mention>,
    aliases: Vec<Alias>,
    composer: Vec<String>,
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

    fn alias(&mut self, alias: &str, path: &str) {
        self.aliases.push(Alias {
            needle: alias.to_owned(),
            target: self.folder.join(path),
            sources: Sources::Scripts,
        });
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
    fn new(dir: PathBuf, mut others: Vec<String>, is_a_guess: bool) -> Self {
        others.extend(made_in(&dir));
        Self {
            dir,
            others,
            is_a_guess,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Numbers(Vec<u64>);

impl Numbers {
    fn of(numbers: impl Iterator<Item = usize>) -> Self {
        let mut words = Vec::new();
        for number in numbers {
            let word = number >> 6;
            if words.len() <= word {
                words.resize(word + 1, 0);
            }
            if let Some(bits) = words.get_mut(word) {
                *bits |= 1 << (number & 63);
            }
        }
        Self(words)
    }

    pub(crate) fn has_new(&mut self, others: &Self) -> bool {
        if self.0.len() < others.0.len() {
            self.0.resize(others.0.len(), 0);
        }
        let mut has_new = false;
        for (known, other) in self.0.iter_mut().zip(&others.0) {
            has_new |= *other & !*known != 0;
            *known |= *other;
        }
        has_new
    }
}

#[derive(Debug, Default)]
pub(crate) struct Direct {
    pub(crate) places: BTreeSet<Place>,
    pub(crate) numbers: Numbers,
    pub(crate) files: BTreeSet<PathBuf>,
    pub(crate) doubt: Option<String>,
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

#[cfg(test)]
thread_local! {
    static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn found_at(folder: &Path, text: &str) -> Option<PathBuf> {
    #[cfg(test)]
    LOOKUPS.set(LOOKUPS.get() + 1);
    real(&folder.join(text)).or_else(|| {
        let fixed = without_glob(text);
        (fixed != text).then(|| real(&folder.join(fixed))).flatten()
    })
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

const OF_THE_SYSTEM: [&str; 26] = [
    "/Applications",
    "/Library",
    "/System",
    "/Users",
    "/bin",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/lib64",
    "/mnt",
    "/nix",
    "/opt",
    "/private",
    "/private/etc",
    "/private/tmp",
    "/private/var",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/tmp",
    "/usr",
    "/var",
];

const WHOLE_OF_THE_SYSTEM: [&str; 11] = [
    "/System", "/bin", "/dev", "/etc", "/lib", "/lib64", "/nix", "/proc", "/sbin", "/sys", "/usr",
];

static OF_THE_PERSON: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let named = std::env::home_dir().into_iter();
    let named: Vec<PathBuf> = named.chain([std::env::temp_dir()]).collect();
    let real_ones: Vec<PathBuf> = named.iter().filter_map(|folder| real(folder)).collect();
    named.into_iter().chain(real_ones).collect()
});

fn is_shared_by_all(path: &Path) -> bool {
    path.parent().is_none()
        || OF_THE_SYSTEM.iter().any(|folder| path == Path::new(folder))
        || OF_THE_PERSON.iter().any(|folder| folder.starts_with(path))
}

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

#[derive(Debug, Clone, Copy)]
pub(crate) struct Above<'a> {
    pub(crate) root: &'a Path,
    pub(crate) workspace: Option<&'a Path>,
}

type Loaded = Arc<Result<Workspace, String>>;

#[derive(Debug, Default)]
struct Memory {
    folders: BTreeMap<(PathBuf, Option<PathBuf>), Arc<Direct>>,
    workspaces: BTreeMap<PathBuf, Option<Loaded>>,
    manifests: BTreeMap<PathBuf, Arc<[PathBuf]>>,
    names: BTreeMap<PathBuf, Arc<Names>>,
    targets: HashMap<(PathBuf, PathBuf), Option<Arc<Target>>>,
    tables: HashMap<PathBuf, Option<Arc<toml::Table>>>,
}

#[derive(Debug)]
struct Target {
    path: PathBuf,
    place: Place,
}

#[derive(Debug, Default)]
pub(crate) struct Known {
    memory: Mutex<Memory>,
    names: Mutex<BTreeMap<PathBuf, Arc<Names>>>,
    numbers: Mutex<HashMap<PathBuf, usize>>,
}

fn manifests_in(folder: &Path, others: &BTreeSet<PathBuf>) -> Arc<[PathBuf]> {
    every_file(folder, others)
        .into_iter()
        .filter(|path| is_manifest(&path.to_string_lossy()))
        .collect()
}

impl Known {
    fn memory<T>(&self, look: impl FnOnce(&mut Memory) -> T) -> T {
        look(&mut self.memory.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn names_in(&self, folder: &Path) -> Arc<Names> {
        if let Some(known) = self.memory(|memory| memory.names.get(folder).cloned()) {
            return known;
        }
        let kept = || self.names.lock().unwrap_or_else(PoisonError::into_inner);
        let before = kept().get(folder).cloned();
        let (names, may_be_kept) = Names::of(folder, before);
        if may_be_kept {
            drop(kept().insert(folder.to_path_buf(), Arc::clone(&names)));
        }
        drop(self.memory(|memory| {
            memory
                .names
                .insert(folder.to_path_buf(), Arc::clone(&names))
        }));
        names
    }

    fn table(&self, path: &Path) -> Option<Arc<toml::Table>> {
        if let Some(known) = self.memory(|memory| memory.tables.get(path).cloned()) {
            return known;
        }
        let found = read(path).and_then(|text| text.parse().ok()).map(Arc::new);
        drop(self.memory(|memory| memory.tables.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn target(&self, named: &Path, base: &Path) -> Option<Arc<Target>> {
        let key = (named.to_path_buf(), base.to_path_buf());
        if let Some(known) = self.memory(|memory| memory.targets.get(&key).cloned()) {
            return known;
        }
        let found = found_at(Path::new(""), &named.to_string_lossy()).map(|path| {
            let place = Place::new(package_of(&path, base), Vec::new(), false);
            Arc::new(Target { path, place })
        });
        drop(self.memory(|memory| memory.targets.insert(key, found.clone())));
        found
    }

    fn manifests_of_a_far_folder(&self, folder: &Path) -> Arc<[PathBuf]> {
        if let Some(known) = self.memory(|memory| memory.manifests.get(folder).cloned()) {
            return known;
        }
        let found = manifests_in(folder, &BTreeSet::new());
        drop(self.memory(|memory| {
            memory
                .manifests
                .insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    pub(crate) fn knows(&self, dir: &Path, workspace: Option<&Path>) -> bool {
        let key = (dir.to_path_buf(), workspace.map(Path::to_path_buf));
        self.memory(|memory| memory.folders.contains_key(&key))
    }

    pub(crate) fn forget(&self) {
        self.memory(|memory| *memory = Memory::default());
    }

    fn numbers_of(&self, places: &BTreeSet<Place>) -> Numbers {
        let mut numbers = self.numbers.lock().unwrap_or_else(PoisonError::into_inner);
        Numbers::of(places.iter().map(|place| {
            let next = numbers.len();
            *numbers.entry(place.dir.clone()).or_insert(next)
        }))
    }

    pub(crate) fn of(
        &self,
        dir: &Path,
        manifests: Option<&[PathBuf]>,
        above: Above<'_>,
    ) -> Arc<Direct> {
        let key = (dir.to_path_buf(), above.workspace.map(Path::to_path_buf));
        if let Some(known) = self.memory(|memory| memory.folders.get(&key).cloned()) {
            return known;
        }
        let found = match manifests {
            Some([]) => Arc::default(),
            Some(manifests) => Arc::new(self.look(dir, manifests, above)),
            None => Arc::new(self.look(dir, &manifests_in(dir, &BTreeSet::new()), above)),
        };
        drop(self.memory(|memory| memory.folders.insert(key, Arc::clone(&found))));
        found
    }

    fn look(&self, dir: &Path, manifests: &[PathBuf], above: Above<'_>) -> Direct {
        let Some(dir) = real(dir) else {
            return Direct::default();
        };
        let repository = dir.ancestors().find(|folder| folder.join(".git").exists());
        let root = || real(above.root).filter(|root| dir.starts_with(root));
        let mut reader = Reader {
            known: self,
            top: repository.map(Path::to_path_buf).or_else(root),
            dir,
            workspace: above.workspace.and_then(real),
            found: Direct::default(),
            read: BTreeSet::new(),
            texts: Vec::new(),
            aliases: Vec::new(),
            properties: BTreeMap::new(),
            wanted_of_maven: BTreeSet::new(),
        };
        reader.look(manifests);
        let mut found = reader.found;
        found.numbers = self.numbers_of(&found.places);
        found
    }

    pub(crate) fn reach(&self, workspace: &Workspace, package: &Path) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        let others: BTreeSet<PathBuf> = workspace
            .packages
            .iter()
            .map(|other| workspace.abs(other))
            .filter(|other| other != package && other.starts_with(package))
            .collect();
        let above = |is_near: bool| Above {
            root: &workspace.root,
            workspace: is_near.then_some(workspace.root.as_path()),
        };
        let own = self.of(package, Some(&manifests_in(package, &others)), above(true));
        let mut left = vec![own];
        while let Some(direct) = left.pop() {
            found.extend(direct.files.iter().cloned());
            for place in &direct.places {
                if found.insert(place.dir.clone()) {
                    let manifests = self.manifests_of_a_far_folder(&place.dir);
                    left.push(self.of(&place.dir, Some(&manifests), above(false)));
                }
            }
        }
        found
    }
}

#[derive(Debug)]
struct Reader<'a> {
    known: &'a Known,
    dir: PathBuf,
    top: Option<PathBuf>,
    workspace: Option<PathBuf>,
    found: Direct,
    read: BTreeSet<PathBuf>,
    texts: Vec<(PathBuf, String)>,
    aliases: Vec<Alias>,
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
        let is_at_the_top = self.top.as_deref().is_none_or(|top| top == self.dir);
        for path in manifests {
            let Some(path) = real(path) else {
                continue;
            };
            let Some(text) = read(&path) else {
                continue;
            };
            if !is_at_the_top || !self.is_of_no_use(&path, &text) {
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
        if let Some(path) = real(path)
            && let Some(text) = read(&path)
        {
            _ = self.found.files.insert(path.clone());
            self.manifest(&path, &text);
        }
    }

    fn is_of_no_use(&self, path: &Path, text: &str) -> bool {
        let format = path.to_str().and_then(manifests::format_of);
        format.is_some_and(|format| {
            format.needs_a_sign()
                && !matches!(format, Format::Dart | Format::Solution)
                && path.starts_with(&self.dir)
                && (!manifests::leads_out(text, 0)
                    || !manifests::leads_out(text, self.depth_of(path)))
        })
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
        if !may_be_left_out || manifests::leads_out(text, self.depth_of(path)) {
            self.read_as(format, path, text);
        }
    }

    fn read_as(&mut self, format: Format, path: &Path, text: &str) {
        if !self.read.insert(path.to_path_buf()) {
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
        mentions.properties = std::mem::take(&mut self.properties);
        look(&mut mentions);
        self.properties = std::mem::take(&mut mentions.properties);
        self.take(path, mentions);
    }

    fn take(&mut self, manifest: &Path, mentions: Mentions) {
        let mut sure = BTreeSet::new();
        let mut doubts = false;
        let mut has_other = false;
        let (seen, named): (Vec<_>, Vec<_>) = mentions
            .all
            .into_iter()
            .partition(|mention| mention.way == Way::Seen);
        for mention in named.into_iter().chain(seen) {
            let mut is_found = false;
            for group in &mention.groups {
                let Some(path) = self.first(&mentions.folder, group, mention.way) else {
                    continue;
                };
                is_found = true;
                if self.is_of_the_system(&path) {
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
        self.aliases.extend(mentions.aliases);
        self.wanted_of_maven.extend(mentions.wanted_of_maven);
        self.follow_composer(manifest, &mentions.folder, &mentions.composer);
    }

    fn doubt(&mut self, manifest: &Path, why: &str) {
        let is_of_windows = manifest.extension().is_some_and(|end| end == "vcxproj");
        if folder_of(manifest) != self.dir || is_of_windows {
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

    fn first(&self, folder: &Path, texts: &[String], way: Way) -> Option<PathBuf> {
        if way == Way::Top {
            let top = self.top.as_deref().unwrap_or(folder);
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

    fn is_of_the_system(&self, path: &Path) -> bool {
        let top = self.top.as_deref().filter(|top| top.parent().is_some());
        if top.is_some_and(|top| path.starts_with(top)) {
            return false;
        }
        let around = top.and_then(Path::parent);
        let around = around.filter(|around| !is_shared_by_all(around));
        let is_beside = around.is_some_and(|around| path.starts_with(around));
        let is_inside = |folder: &&str| path.starts_with(folder);
        is_shared_by_all(path) || !is_beside && WHOLE_OF_THE_SYSTEM.iter().any(is_inside)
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
        if let Some(format) = format
            && let Some(text) = read(path)
        {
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
            let is_near = self.top.as_deref().is_some_and(|top| path.starts_with(top));
            let has_the_same = manifest
                .file_name()
                .is_some_and(|name| path.join(name).is_file());
            if !is_near && !has_the_same {
                self.doubt(manifest, "names a folder above the repository");
                return;
            }
            let own = own.to_string_lossy().replace('\\', "/");
            others.push(format!("!{}/**", globset::escape(&own)));
        }
        _ = self
            .found
            .places
            .insert(Place::new(path.to_path_buf(), others, way == Way::Seen));
    }

    fn upstream(&mut self, upstream: &Upstream) {
        let Some(dir) = real(&upstream.dir).filter(|dir| !dir.starts_with(&self.dir)) else {
            return;
        };
        let mut others = upstream.others.clone();
        if let Ok(own) = self.dir.strip_prefix(&dir) {
            let own = own.to_string_lossy().replace('\\', "/");
            others.push(format!("!{}/**", globset::escape(&own)));
        }
        _ = self.found.places.insert(Place::new(dir, others, true));
    }

    fn follow_aliases(&mut self) {
        let mut aliases = std::mem::take(&mut self.aliases);
        let with_star: Vec<Alias> = aliases.extract_if(.., |alias| alias.has_star()).collect();
        self.follow_stars(&with_star);
        aliases.retain(|alias| {
            !alias.target.starts_with(&self.dir)
                || self
                    .target(&alias.target)
                    .is_some_and(|target| self.is_outside(&target.path))
        });
        if aliases.is_empty() {
            return;
        }
        let mut left = vec![self.dir.clone()];
        while let Some(folder) = left.pop() {
            let names = self.known.names_in(&folder);
            let used = aliases.extract_if(.., |alias| names.has(alias));
            left.extend(used.filter_map(|alias| self.use_alias(&alias.target)));
        }
    }

    fn is_outside(&self, target: &Path) -> bool {
        !target.starts_with(&self.dir) && !self.dir.starts_with(target)
    }

    fn follow_stars(&mut self, aliases: &[Alias]) {
        if aliases.is_empty() {
            return;
        }
        let mut left = vec![self.dir.clone()];
        let mut seen = BTreeSet::new();
        while let Some(folder) = left.pop() {
            let names = self.known.names_in(&folder);
            for alias in aliases {
                let pattern = alias.target.to_string_lossy();
                for rest in names.after(&alias.needle) {
                    let path = PathBuf::from(pattern.replacen('*', rest, 1));
                    let near = path.ancestors().take(2).find_map(real);
                    let Some(target) = near.filter(|path| seen.insert(path.clone())) else {
                        continue;
                    };
                    left.extend(self.use_alias(&target));
                }
            }
        }
    }

    fn target(&self, named: &Path) -> Option<Arc<Target>> {
        let base = self.top.as_deref().unwrap_or(&self.dir);
        self.known.target(named, base)
    }

    fn use_alias(&mut self, named: &Path) -> Option<PathBuf> {
        let target = self.target(named)?;
        if !self.is_outside(&target.path)
            || is_installed(&target.path, &self.dir)
            || self.is_of_the_system(&target.path)
        {
            return None;
        }
        let place = &target.place;
        if !self.dir.starts_with(&place.dir) {
            let is_new = self.found.places.insert(place.clone());
            return is_new.then(|| place.dir.clone());
        }
        if target.path.is_file() {
            _ = self.found.files.insert(target.path.clone());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Above, Known, LOOKUPS, Numbers};

    #[test]
    fn numbers_are_new_once() {
        let of = |all: &[usize]| Numbers::of(all.iter().copied());
        let mut known = Numbers::default();
        assert!(!known.has_new(&of(&[])));
        assert!(known.has_new(&of(&[0, 63])));
        assert!(!known.has_new(&of(&[63])));
        assert!(known.has_new(&of(&[63, 64, 300])));
        assert!(!known.has_new(&of(&[0, 64, 300])));
        assert!(known.has_new(&of(&[1])));
        assert!(!known.has_new(&of(&[0, 1, 63, 64, 300])));
    }

    #[test]
    fn aliases_that_many_packages_share_are_looked_up_once() {
        const COUNT: usize = 150;
        let folder = tempfile::tempdir().unwrap();
        let top = dunce::canonicalize(folder.path()).unwrap();
        let named = (0..COUNT).map(|at| format!("\"@x/l{at}\": [\"libs/l{at}/src/index.ts\"]"));
        let paths = named.collect::<Vec<_>>().join(", ");
        let base = format!(
            "{{ \"compilerOptions\": {{ \"baseUrl\": \".\", \"paths\": {{ {paths} }} }} }}\n"
        );
        std::fs::write(top.join("tsconfig.base.json"), base).unwrap();
        let libs: Vec<_> = (0..COUNT)
            .map(|at| top.join(format!("libs/l{at}")))
            .collect();
        for (at, lib) in libs.iter().enumerate() {
            std::fs::create_dir_all(lib.join("src")).unwrap();
            let extends = "{ \"extends\": \"../../tsconfig.base.json\" }\n";
            std::fs::write(lib.join("tsconfig.json"), extends).unwrap();
            let uses: Vec<String> = (1..4)
                .map(|step| format!("import \"@x/l{}\";\n", (at * 7 + step) % COUNT))
                .collect();
            std::fs::write(lib.join("src/index.ts"), uses.concat()).unwrap();
        }
        let known = Known::default();
        let above = Above {
            root: &top,
            workspace: Some(&top),
        };
        let before = LOOKUPS.get();
        for lib in &libs {
            let reached = known.of(lib, None, above).places.len();
            assert!(reached >= COUNT - 1, "{}: {reached}", lib.display());
        }
        let lookups = LOOKUPS.get() - before;
        assert!(lookups < 10 * COUNT, "{lookups} lookups");
    }
}
