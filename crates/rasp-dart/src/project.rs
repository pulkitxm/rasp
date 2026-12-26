use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::config::{Cached, cached, lower_bound, read};
use crate::constraint::{Constraint, PackageVersion};
use crate::lint::sets;
use crate::lint::settings::pattern;
use crate::options::Version;

const MOST_GLOB_FOLDERS: usize = 100_000;
const MIRROR: &str = "pub.flutter-io.cn";
const DEVICES_WITH_A_SIGN: [&str; 8] = [
    "conin$", "conout$", "com¹", "com²", "com³", "lpt¹", "lpt²", "lpt³",
];
const DEFAULT_HOSTS: [&str; 3] = ["pub.dev", "pub.dartlang.org", MIRROR];

type Folder = Option<Arc<Path>>;
type Folders = HashMap<Arc<str>, Folder>;
type Constraints = HashMap<Arc<str>, Option<Constraint>>;

#[derive(Debug, Default)]
struct Section {
    constraints: Constraints,
    folders: Folders,
}

#[derive(Debug, Default)]
pub(crate) struct Pubspec {
    exists: bool,
    pub(crate) version: Option<Version>,
    name: Option<Arc<str>>,
    is_member: bool,
    members: Vec<String>,
    dependencies: Section,
    dev_dependencies: Section,
    overrides: Section,
    pub(crate) is_damaged: bool,
    are_overrides_damaged: bool,
}

#[derive(Debug, Default)]
struct Lock {
    versions: HashMap<Arc<str>, Option<PackageVersion>>,
    folders: Folders,
    forks: HashSet<Arc<str>>,
    mirrored: HashSet<Arc<str>>,
    direct: Vec<Arc<str>>,
    is_damaged: bool,
}

impl Lock {
    fn allows(&self, name: &str, wanted: Option<&Constraint>) -> bool {
        wanted.is_none_or(|wanted| match self.versions.get(name) {
            Some(Some(locked)) => wanted.allows(locked),
            Some(None) => !self.forks.contains(name),
            None => false,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Local {
    pub(crate) scope: Option<PathBuf>,
    folders: Folders,
    listed: HashSet<Arc<str>>,
    lint_sets: HashMap<Arc<str>, Vec<Option<Constraint>>>,
    overrides: Constraints,
    damaged: BTreeSet<PathBuf>,
    lock: Arc<Lock>,
    is_current: bool,
    has_unknown_root: bool,
}

impl Local {
    fn require(
        &mut self,
        section: &Section,
        open: &mut Vec<Arc<Path>>,
        stale: &mut HashSet<Arc<str>>,
    ) {
        for (name, constraint) in &section.constraints {
            if self.overrides.contains_key(name) {
                continue;
            }
            if sets::is_known(name) {
                let known = self.lint_sets.entry(Arc::clone(name)).or_default();
                if !known.contains(constraint) {
                    known.push(constraint.clone());
                }
            }
            if !self.lock.allows(name, constraint.as_ref()) {
                _ = stale.insert(Arc::clone(name));
            }
            if let Some(folder) = section.folders.get(name) {
                self.place(name, folder, open);
            }
        }
    }

    fn place(&mut self, name: &Arc<str>, folder: &Folder, open: &mut Vec<Arc<Path>>) {
        if !self.folders.contains_key(name) {
            _ = self.folders.insert(Arc::clone(name), folder.clone());
            open.extend(folder.clone());
        }
    }

    fn note_damage(&mut self, directory: &Path, pubspec: &Pubspec) {
        if pubspec.is_damaged {
            _ = self.damaged.insert(directory.join("pubspec.yaml"));
        }
        if pubspec.are_overrides_damaged {
            _ = self
                .damaged
                .insert(directory.join("pubspec_overrides.yaml"));
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Folder> {
        let locked = || self.lock.folders.get(name).filter(|_| self.is_current);
        self.folders.get(name).or_else(locked)
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.damaged.is_empty() && !self.lock.is_damaged && !self.has_unknown_root
    }

    pub(crate) fn lint_sets(&self) -> impl Iterator<Item = &str> {
        let overridden = self.overrides.keys().filter(|name| sets::is_known(name));
        self.lint_sets.keys().chain(overridden).map(|name| &**name)
    }

    pub(crate) fn can_have(&self, package: &str) -> bool {
        self.scope.is_none()
            || !self.is_complete()
            || self.listed.contains(package)
            || self.overrides.contains_key(package)
            || self.lint_sets.contains_key(package)
            || self.folders.contains_key(package)
            || self.is_current && self.lock.versions.contains_key(package)
            || self.lint_sets().any(|set| sets::can_need(set, package))
    }

    pub(crate) fn pinned(&self, package: &str) -> Pinned {
        if self.scope.is_none() {
            return Pinned::Unknown;
        }
        let overridden = self.overrides.get(package);
        let wanted = match overridden {
            Some(constraint) => vec![constraint.clone()],
            None => self.lint_sets.get(package).cloned().unwrap_or_default(),
        };
        let locked = self.lock.versions.get(package);
        if wanted.is_empty() && (locked.is_none() || !self.is_current) {
            return if self.is_complete() {
                Pinned::Unlisted
            } else {
                Pinned::Unknown
            };
        }
        let wanted: Option<Vec<Constraint>> = wanted.into_iter().collect();
        let Some(mut wanted) = wanted else {
            return Pinned::Elsewhere;
        };
        match locked {
            Some(None) if self.is_current => Pinned::Elsewhere,
            Some(Some(locked)) if self.is_current && !self.lock.mirrored.contains(package) => {
                Pinned::Fixed(Constraint::exactly(locked.clone()))
            }
            _ if !self.damaged.is_empty() => Pinned::Unknown,
            _ if overridden.is_some() => Pinned::Fixed(wanted.pop().unwrap_or_default()),
            _ => Pinned::To(wanted),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Projects {
    pubspecs: Cached<Result<Arc<Pubspec>, String>>,
    locks: Cached<Result<Arc<Lock>, String>>,
    locals: Cached<Result<Arc<Local>, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pinned {
    Unlisted,
    Unknown,
    Elsewhere,
    To(Vec<Constraint>),
    Fixed(Constraint),
}

pub(crate) fn is_default_host(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| {
        url.host_str()
            .is_some_and(|host| DEFAULT_HOSTS.contains(&host))
    })
}

fn is_mirror(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.host_str() == Some(MIRROR))
}

pub(crate) fn is_from_default_host(root: &Path) -> bool {
    root.parent()
        .filter(|host| {
            host.parent()
                .is_some_and(|hosted| hosted.ends_with("hosted"))
        })
        .and_then(Path::file_name)
        .is_some_and(|host| DEFAULT_HOSTS.iter().any(|known| host == *known))
}

pub(crate) fn normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if normal.parent().is_some() => {
                _ = normal.pop();
            }
            _ => normal.push(component),
        }
    }
    normal
}

fn is_a_device(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    DEVICES_WITH_A_SIGN.contains(&stem.trim_end())
}

pub(crate) fn plain(path: &Path) -> &Path {
    let plain = dunce::simplified(path);
    if plain != path && path.iter().any(is_a_device) {
        path
    } else {
        plain
    }
}

pub(crate) fn below(folder: &Path, uri: &str) -> Option<PathBuf> {
    let base = Url::from_directory_path(normal(folder)).ok()?;
    base.join(uri).ok()?.to_file_path().ok()
}

fn is_the_public_package(name: &str, hosted: &Value) -> bool {
    match hosted {
        Value::String(url) => url == name || is_default_host(url),
        Value::Mapping(hosted) => {
            let text = |key: &str| hosted.get(key).and_then(Value::as_str);
            text("name").is_none_or(|known| known == name)
                && text("url").is_none_or(is_default_host)
        }
        _ => false,
    }
}

fn constraint(name: &str, source: &Value) -> Option<Constraint> {
    match source {
        Value::Null => Some(Constraint::default()),
        Value::Mapping(source) => {
            let is_public = source.iter().all(|(key, value)| match key.as_str() {
                Some("hosted") => is_the_public_package(name, value),
                Some("version") => true,
                _ => false,
            });
            match source.get("version") {
                _ if !is_public => None,
                Some(version) => Constraint::parse(version.as_str()?),
                None => Some(Constraint::default()),
            }
        }
        _ => Constraint::parse(source.as_str()?),
    }
}

#[derive(Debug, Default)]
pub(crate) struct Project {
    pub(crate) folder: Option<PathBuf>,
    pubspec: Arc<Pubspec>,
}

impl Project {
    pub(crate) fn name(&self) -> Option<&str> {
        self.pubspec.name.as_deref()
    }

    pub(crate) fn is_named(&self, package: &str) -> bool {
        self.name() == Some(package)
    }

    pub(crate) fn lists(&self, package: &str) -> bool {
        self.pubspec.lists(package, true)
            || self.pubspec.overrides.constraints.contains_key(package)
    }

    pub(crate) fn depends_on(&self, package: &str, in_development: bool) -> Option<bool> {
        if self.pubspec.is_damaged {
            return None;
        }
        let is_listed = self.pubspec.lists(package, in_development);
        Some(self.name().is_none_or(|name| name == package) || is_listed)
    }
}

impl Pubspec {
    fn lists(&self, package: &str, in_development: bool) -> bool {
        self.dependencies.constraints.contains_key(package)
            || in_development && self.dev_dependencies.constraints.contains_key(package)
    }

    fn new(directory: &Path, pubspec: &Value, overrides: &Value) -> Self {
        let text = |key: &str| pubspec.get(key).and_then(Value::as_str);
        let own = |key: &str| overrides.get(key).or_else(|| pubspec.get(key));
        let overridden = match overrides.get("dependency_overrides") {
            Some(_) => overrides,
            None => pubspec,
        };
        Self {
            exists: true,
            version: pubspec
                .get("environment")
                .and_then(|environment| lower_bound(environment.get("sdk")?.as_str()?)),
            name: text("name").map(Arc::from),
            is_member: own("resolution").and_then(Value::as_str) == Some("workspace"),
            members: own("workspace")
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
                .filter_map(|member| member.as_str().map(str::to_owned))
                .collect(),
            dependencies: Section::new(directory, pubspec, "dependencies"),
            dev_dependencies: Section::new(directory, pubspec, "dev_dependencies"),
            overrides: Section::new(directory, overridden, "dependency_overrides"),
            is_damaged: false,
            are_overrides_damaged: false,
        }
    }
}

impl Section {
    fn new(directory: &Path, pubspec: &Value, section: &str) -> Self {
        let none = Mapping::new();
        let packages = pubspec.get(section).and_then(Value::as_mapping);
        let mut found = Self::default();
        for (name, source) in packages.unwrap_or(&none) {
            let Some(name) = name.as_str() else {
                continue;
            };
            let constraint = constraint(name, source);
            let name: Arc<str> = Arc::from(name);
            if constraint.is_none() && source.get("sdk").is_none() {
                let folder = source.get("path").and_then(Value::as_str);
                let folder = folder.map(|path| Arc::from(normal(&directory.join(path))));
                _ = found.folders.insert(Arc::clone(&name), folder);
            }
            _ = found.constraints.insert(name, constraint);
        }
        found
    }
}

impl Lock {
    fn new(directory: &Path, lock: Option<&Value>) -> Self {
        let is_damaged = lock.is_none_or(|lock| !lock.is_mapping() && !lock.is_null());
        let packages = lock
            .and_then(|lock| lock.get("packages"))
            .and_then(Value::as_mapping);
        let mut versions = HashMap::new();
        let mut folders = Folders::new();
        let mut forks = HashSet::new();
        let mut mirrored = HashSet::new();
        let mut direct = Vec::new();
        for (name, package) in packages.into_iter().flatten() {
            let Some(name) = name.as_str().map(Arc::<str>::from) else {
                continue;
            };
            let text = |key: &str| package.get(key).and_then(Value::as_str);
            let description = package.get("description");
            let described = |key: &str| description?.get(key)?.as_str();
            let version = match text("source") {
                Some("hosted") if described("url").is_none_or(is_default_host) => {
                    text("version").and_then(PackageVersion::parse)
                }
                Some("sdk") => None,
                _ => {
                    let folder = described("path").filter(|_| text("source") == Some("path"));
                    let folder = folder.map(|folder| Arc::from(normal(&directory.join(folder))));
                    _ = folders.insert(Arc::clone(&name), folder);
                    None
                }
            };
            if described("url").is_some_and(is_mirror) {
                _ = mirrored.insert(Arc::clone(&name));
            }
            if matches!(text("source"), Some("git" | "path")) {
                _ = forks.insert(Arc::clone(&name));
            }
            if text("dependency").is_some_and(|kind| kind.starts_with("direct")) {
                direct.push(Arc::clone(&name));
            }
            _ = versions.insert(name, version);
        }
        Self {
            versions,
            folders,
            forks,
            mirrored,
            direct,
            is_damaged,
        }
    }
}

fn parsed(content: &[u8]) -> Option<Value> {
    yaml(content).ok()
}

pub(crate) fn yaml(content: &[u8]) -> serde_yaml_ng::Result<Value> {
    serde_yaml_ng::from_slice(content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(content))
}

fn members_like(directory: &Path, glob: &str) -> Option<Vec<PathBuf>> {
    let mut parts = glob.split('/').peekable();
    let mut folder = directory.to_path_buf();
    while let Some(part) = parts.next_if(|part| !part.contains(['*', '?', '[', '{'])) {
        folder.push(part);
    }
    let folder = normal(&folder);
    let parts: Vec<&str> = parts.filter(|part| !matches!(*part, "" | ".")).collect();
    let glob = parts.join("/");
    if glob.is_empty() {
        return Some(vec![folder]);
    }
    let mut found = Vec::new();
    let regex = pattern(&glob)?;
    let levels = if glob.contains("**") {
        usize::MAX
    } else {
        glob.matches('/').count()
    };
    let mut open = vec![(folder, String::new(), 0)];
    let mut seen = 0;
    while let Some((folder, prefix, level)) = open.pop() {
        let mut names: Vec<OsString> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name())
            .collect();
        names.sort();
        seen += names.len();
        if seen > MOST_GLOB_FOLDERS {
            return None;
        }
        for name in names {
            let path = format!("{prefix}{}", name.to_string_lossy());
            if regex.is_match(&path) {
                found.push(folder.join(&name));
            }
            if level < levels {
                open.push((folder.join(&name), format!("{path}/"), level + 1));
            }
        }
    }
    Some(found)
}

impl Projects {
    pub(crate) fn project_of(&self, file: &Path) -> Project {
        file.ancestors()
            .skip(1)
            .filter_map(|folder| Some((folder, self.pubspec(folder).ok()?)))
            .find(|(_, pubspec)| pubspec.exists)
            .map_or_else(Project::default, |(folder, pubspec)| Project {
                folder: Some(folder.to_path_buf()),
                pubspec,
            })
    }

    pub(crate) fn library_of(&self, file: &Path) -> Option<(String, PathBuf)> {
        let Project { folder, pubspec } = self.project_of(file);
        let folder = folder?;
        let is_in_workspace = pubspec.is_member
            || folder.ancestors().any(|folder| {
                !self
                    .pubspec(folder)
                    .is_ok_and(|found| found.members.is_empty())
            });
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let name = pubspec
            .name
            .as_ref()
            .filter(|name| !name.is_empty() && name.chars().all(is_plain))?;
        let is_clear = !is_in_workspace && !pubspec.is_damaged && !pubspec.are_overrides_damaged;
        is_clear.then(|| (name.to_string(), folder.join("lib")))
    }

    pub(crate) fn pubspec(&self, directory: &Path) -> Result<Arc<Pubspec>, String> {
        cached(&self.pubspecs, directory, || {
            let Some(content) = read(&directory.join("pubspec.yaml"))? else {
                return Ok(Arc::default());
            };
            let pubspec = parsed(&content);
            let overrides = match read(&directory.join("pubspec_overrides.yaml"))? {
                Some(content) => parsed(&content),
                None => Some(Value::Null),
            };
            let is_usable = |value: &Value| value.is_mapping() || value.is_null();
            let mut found = Pubspec::new(
                directory,
                pubspec.as_ref().unwrap_or(&Value::Null),
                overrides.as_ref().unwrap_or(&Value::Null),
            );
            found.is_damaged = !pubspec.as_ref().is_some_and(is_usable);
            found.are_overrides_damaged = !overrides.as_ref().is_some_and(is_usable);
            Ok(Arc::new(found))
        })
    }

    fn lock(&self, directory: &Path) -> Result<Arc<Lock>, String> {
        cached(&self.locks, directory, || {
            Ok(Arc::new(match read(&directory.join("pubspec.lock"))? {
                Some(content) => Lock::new(directory, parsed(&content).as_ref()),
                None => Lock::default(),
            }))
        })
    }

    fn workspace_of(&self, directory: &Path) -> Result<PathBuf, String> {
        if !self.pubspec(directory)?.is_member {
            return Ok(directory.to_path_buf());
        }
        for parent in directory.ancestors().skip(1) {
            let pubspec = self.pubspec(parent)?;
            if !pubspec.members.is_empty() && !pubspec.is_member {
                return Ok(parent.to_path_buf());
            }
        }
        Ok(directory.to_path_buf())
    }

    fn read_local(&self, root: &Path) -> Result<Local, String> {
        let lock = self.lock(root)?;
        let mut local = Local {
            scope: Some(root.to_path_buf()),
            lock,
            ..Local::default()
        };
        let mut members = Vec::new();
        let mut visited = HashSet::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(directory) = folders.pop() {
            let directory: Arc<Path> = Arc::from(directory);
            if !visited.insert(Arc::clone(&directory)) {
                continue;
            }
            let pubspec = self.pubspec(&directory)?;
            local.note_damage(&directory, &pubspec);
            if let Some(name) = &pubspec.name {
                local.place(name, &Some(Arc::clone(&directory)), &mut Vec::new());
            }
            for member in &pubspec.members {
                match members_like(&directory, member) {
                    Some(members) => folders.extend(members),
                    None => _ = local.damaged.insert(directory.join("pubspec.yaml")),
                }
            }
            members.push(pubspec);
        }
        local.has_unknown_root = self.pubspec(root)?.is_member;
        if local.has_unknown_root {
            for directory in root.ancestors().skip(1) {
                local.note_damage(directory, &*self.pubspec(directory)?);
            }
        }
        let mut open = Vec::new();
        let mut stale = HashSet::new();
        for pubspec in &members {
            for (name, constraint) in &pubspec.overrides.constraints {
                if !local.overrides.contains_key(name) {
                    _ = local.overrides.insert(Arc::clone(name), constraint.clone());
                    if let Some(folder) = pubspec.overrides.folders.get(name) {
                        local.place(name, folder, &mut open);
                    }
                    if !local.lock.allows(name, constraint.as_ref()) {
                        _ = stale.insert(Arc::clone(name));
                    }
                }
            }
        }
        for pubspec in &members {
            for section in [&pubspec.dependencies, &pubspec.dev_dependencies] {
                local.listed.extend(section.constraints.keys().cloned());
                local.require(section, &mut open, &mut stale);
            }
        }
        while let Some(directory) = open.pop() {
            if visited.insert(Arc::clone(&directory)) {
                let pubspec = self.pubspec(&directory)?;
                if pubspec.is_damaged {
                    _ = local.damaged.insert(directory.join("pubspec.yaml"));
                }
                local.require(&pubspec.dependencies, &mut open, &mut stale);
            }
        }
        let folders = &local.folders;
        let is_listed =
            |name: &Arc<str>| local.listed.contains(name) || local.overrides.contains_key(name);
        local.is_current = stale.iter().all(|name| folders.contains_key(name))
            && local.lock.direct.iter().all(is_listed);
        Ok(local)
    }

    pub(crate) fn local(&self, directory: &Path) -> Result<Arc<Local>, String> {
        for directory in directory.ancestors() {
            if self.pubspec(directory)?.exists {
                let root = self.workspace_of(directory)?;
                return cached(&self.locals, &root, || self.read_local(&root).map(Arc::new));
            }
        }
        Ok(Arc::default())
    }

    pub(crate) fn damaged(&self, directory: &Path) -> Result<BTreeSet<PathBuf>, String> {
        let local = self.local(directory)?;
        let mut damaged = local.damaged.clone();
        if let Some(root) = local.scope.as_ref().filter(|_| local.lock.is_damaged) {
            _ = damaged.insert(root.join("pubspec.lock"));
        }
        Ok(damaged)
    }
}
