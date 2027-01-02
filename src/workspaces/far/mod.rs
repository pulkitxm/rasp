mod above;
mod code;
mod manifests;
mod names;
mod once;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use self::manifests::Format;
use self::names::Names;
use self::once::{Aliases, KeyOfFolder, Memory, Understood};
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

#[derive(Debug, Clone)]
struct Alias {
    needle: String,
    target: PathBuf,
    pattern: Option<PathBuf>,
    sources: Sources,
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

impl Alias {
    fn has_an_inner_star(&self) -> bool {
        let pattern = self
            .pattern
            .as_ref()
            .map(|pattern| pattern.to_string_lossy());
        !self.needle.is_empty() && pattern.is_some_and(|pattern| !pattern.ends_with("/*"))
    }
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
            pattern: path.contains('*').then(|| self.folder.join(path)),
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

#[derive(Debug, Default, Clone)]
pub(crate) struct Direct {
    pub(crate) places: BTreeSet<Place>,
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

fn found_at(folder: &Path, text: &str) -> Option<PathBuf> {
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

#[derive(Debug, Default)]
pub(crate) struct Known {
    memory: Mutex<Memory>,
    names: Mutex<BTreeMap<PathBuf, Arc<Names>>>,
    understood: Mutex<HashMap<PathBuf, Arc<Understood>>>,
    #[cfg(test)]
    pub(crate) looks: std::sync::atomic::AtomicUsize,
}

fn manifests_in(folder: &Path, others: &BTreeSet<PathBuf>) -> Arc<[PathBuf]> {
    every_file(folder, others)
        .into_iter()
        .filter(|path| is_manifest(&path.to_string_lossy()))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Listed {
    OfTheFolder,
    WithIgnored,
    WithoutOtherPackages,
    Walked,
}

fn key_of(dir: &Path, workspace: Option<&Path>, listed: Listed) -> KeyOfFolder {
    (
        dir.as_os_str().to_owned(),
        workspace.map(|folder| folder.as_os_str().to_owned()),
        listed,
    )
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
        let (names, may_be_kept) = Names::of(&self.files_of(folder), before);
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

    fn manifests_of_a_far_folder(&self, folder: &Path) -> Arc<[PathBuf]> {
        if let Some(known) = self.memory(|memory| memory.manifests.get(folder).cloned()) {
            return known;
        }
        let files = self.files_of(folder);
        let found = files
            .iter()
            .filter(|path| is_manifest(&path.to_string_lossy()));
        let found: Arc<[PathBuf]> = found.cloned().collect();
        drop(self.memory(|memory| {
            memory
                .manifests
                .insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    pub(crate) fn knows(&self, dir: &Path, workspace: Option<&Path>) -> bool {
        let key = key_of(dir, workspace, Listed::OfTheFolder);
        self.memory(|memory| memory.folders.contains_key(&key))
    }

    pub(crate) fn forget(&self) {
        self.memory(|memory| *memory = Memory::default());
    }

    pub(crate) fn of(
        &self,
        dir: &Path,
        manifests: Option<&[PathBuf]>,
        listed: Listed,
        above: Above<'_>,
    ) -> Arc<Direct> {
        if manifests.is_some_and(<[PathBuf]>::is_empty) {
            return Arc::default();
        }
        let key = key_of(dir, above.workspace, listed);
        if let Some(known) = self.memory(|memory| memory.folders.get(&key).cloned()) {
            return known;
        }
        let Some(manifests) = manifests else {
            return Arc::new(self.look(dir, &self.manifests_of_a_far_folder(dir), above));
        };
        let found = Arc::new(self.look(dir, manifests, above));
        drop(self.memory(|memory| memory.folders.insert(key, Arc::clone(&found))));
        found
    }

    fn look(&self, dir: &Path, manifests: &[PathBuf], above: Above<'_>) -> Direct {
        #[cfg(test)]
        {
            _ = self
                .looks
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let Some(mut reader) = self.reader(dir, manifests, above) else {
            return Direct::default();
        };
        reader.follow_aliases(above.root);
        reader.found
    }

    fn reader(&self, dir: &Path, manifests: &[PathBuf], above: Above<'_>) -> Option<Reader<'_>> {
        let dir = real(dir)?;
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
        Some(reader)
    }

    fn aliases_of(&self, folder: &Path, root: &Path) -> Arc<[PathBuf]> {
        self.carried(folder, || {
            let manifests = self.manifests_of_a_far_folder(folder);
            let above = Above {
                root,
                workspace: None,
            };
            let reader = self.reader(folder, &manifests, above);
            let sets = reader.into_iter().flat_map(|reader| reader.aliases);
            sets.map(|set| set.manifest.clone()).collect()
        })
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
        let manifests = manifests_in(package, &others);
        let listed = Listed::WithoutOtherPackages;
        let own = self.of(package, Some(&manifests), listed, above(true));
        let mut left = vec![own];
        while let Some(direct) = left.pop() {
            found.extend(direct.files.iter().cloned());
            for place in &direct.places {
                if found.insert(place.dir.clone()) {
                    let manifests = self.manifests_of_a_far_folder(&place.dir);
                    let listed = Listed::Walked;
                    left.push(self.of(&place.dir, Some(&manifests), listed, above(false)));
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
                real(path).and_then(|path| Some((path.clone(), read(&path)?)))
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
    }

    fn also(&mut self, path: &Path) {
        if let Some(path) = real(path)
            && let Some(text) = self.known.text(&path)
        {
            _ = self.found.files.insert(path.clone());
            self.manifest(&path, &text);
        }
    }

    fn depth_of(&self, manifest: &Path) -> Option<usize> {
        let inside = manifest.strip_prefix(&self.dir).ok()?;
        Some(folder_of(inside).components().count())
    }

    fn manifest(&mut self, path: &Path, text: &str) {
        let Some(format) = manifests::format_of(&path.to_string_lossy()) else {
            return;
        };
        let depth = self.depth_of(path);
        let may_be_left_out = format.needs_a_sign() && depth.is_some();
        if !may_be_left_out || manifests::leads_out(text, depth.unwrap_or_default()) {
            self.read_as(format, (path, depth), text);
        }
    }

    fn read_as(&mut self, format: Format, (path, depth): (&Path, Option<usize>), text: &str) {
        if !self.read.insert(path.to_path_buf()) {
            return;
        }
        if !format.needs_a_sign() {
            self.mentioned(path, |found| {
                found.depth = depth.unwrap_or_default();
                manifests::read(format, text, found);
            });
            return;
        }
        let understood = || self.known.understood(format, (path, depth), text);
        if matches!(format, Format::TypeScript) && depth.is_none() {
            let (understood, aliases) = self.known.script(path, understood);
            self.take(path, &understood.mentions);
            self.aliases.push(aliases);
            return;
        }
        let understood = understood();
        self.take(path, &understood.mentions);
        if !understood.mentions.aliases.is_empty() {
            let aliases = Aliases::of(path, false, &understood.mentions.aliases);
            self.aliases.push(Arc::new(aliases));
        }
        if let Some(patches) = &understood.patches {
            self.mentioned(path, |found| found.sure(patches));
        }
    }

    fn mentioned(&mut self, path: &Path, look: impl FnOnce(&mut Mentions)) {
        let mut mentions = Mentions::at(&folder_of(path));
        mentions.is_outside = !path.starts_with(&self.dir);
        mentions.properties = std::mem::take(&mut self.properties);
        look(&mut mentions);
        self.properties = std::mem::take(&mut mentions.properties);
        self.take(path, &mentions);
        if !mentions.aliases.is_empty() {
            let aliases = Aliases::of(path, mentions.is_outside, &mentions.aliases);
            self.aliases.push(Arc::new(aliases));
        }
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
                let Some((path, is_absolute)) = self.first(&mentions.folder, group, mention.way)
                else {
                    continue;
                };
                is_found = true;
                let base = self.top.as_deref().unwrap_or(&self.dir);
                if once::is_of_the_system(&path, base, is_absolute) {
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
        self.wanted_of_maven
            .extend(mentions.wanted_of_maven.iter().cloned());
        self.follow_composer(manifest, &mentions.folder, &mentions.composer);
    }

    fn doubt(&mut self, manifest: &Path, why: &str) {
        let folder = folder_of(manifest);
        let is_below = folder.starts_with(&self.dir);
        let is_above = self.dir.starts_with(&folder);
        let is_of_windows = manifest.extension().is_some_and(|end| end == "vcxproj");
        if folder != self.dir && (is_below || is_above) || is_of_windows {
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

    fn first(&self, folder: &Path, texts: &[String], way: Way) -> Option<(PathBuf, bool)> {
        let is_absolute = |text: &String| {
            let text = Path::new(text);
            text.is_absolute()
                && !text.starts_with(folder)
                && !text.starts_with(&self.dir)
                && !self.top.as_ref().is_some_and(|top| text.starts_with(top))
        };
        if way == Way::Top {
            let top = self.top.as_deref().unwrap_or(folder);
            let folders = folder.ancestors().take_while(|at| at.starts_with(top));
            return texts.iter().find_map(|text| {
                let path = folders.clone().find_map(|folder| found_at(folder, text))?;
                Some((path, is_absolute(text)))
            });
        }
        let is_above = |path: &PathBuf| self.dir.starts_with(path) && *path != self.dir;
        let all = texts
            .iter()
            .filter_map(|text| Some((found_at(folder, text)?, is_absolute(text))));
        let mut above = None;
        for (path, is_absolute) in all {
            if !is_above(&path) {
                return Some((path, is_absolute));
            }
            above = above.or(Some((path, is_absolute)));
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
        if let Some(format) = format
            && let Some(text) = self.known.text(path)
        {
            self.read_as(format, (path, self.depth_of(path)), &text);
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
            if !is_near && (!has_the_same || once::holds_a_personal_folder(path)) {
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

    fn follow_aliases(&mut self, root: &Path) {
        let sets = std::mem::take(&mut self.aliases);
        let mut all = sets.iter().flat_map(|set| &set.all);
        if !all.any(|alias| !alias.target.starts_with(&self.dir)) {
            return;
        }
        let mut left: Vec<(PathBuf, &Arc<Aliases>)> =
            sets.iter().map(|set| (self.dir.clone(), set)).collect();
        while let Some((folder, set)) = left.pop() {
            for index in self.known.used(&folder, set).iter() {
                let Some(alias) = set.all.get(*index) else {
                    continue;
                };
                let is_by_name = alias.has_an_inner_star() || self.dir.starts_with(&alias.target);
                let targets = if is_by_name {
                    self.known.names_in(&folder).targets_of(alias)
                } else {
                    vec![alias.target.clone()]
                };
                for reached in targets
                    .iter()
                    .filter_map(|target| self.use_target(target))
                    .collect::<Vec<_>>()
                {
                    let theirs = self.known.aliases_of(&reached, root);
                    let missing = sets.iter().filter(|set| !theirs.contains(&set.manifest));
                    left.extend(missing.map(|set| (reached.clone(), set)));
                }
            }
        }
    }

    fn use_target(&mut self, target: &Path) -> Option<PathBuf> {
        let is_near = target.starts_with(&self.dir) || self.dir.starts_with(target);
        if is_near || is_installed(target, &self.dir) {
            return None;
        }
        let base = self.top.as_deref().unwrap_or(&self.dir);
        let dir = self.known.package(target, base);
        if !self.dir.starts_with(&dir) {
            let place = Place::new(dir.clone(), Vec::new(), false);
            return self.found.places.insert(place).then_some(dir);
        }
        if target.is_file() {
            _ = self.found.files.insert(target.to_path_buf());
        }
        None
    }
}
