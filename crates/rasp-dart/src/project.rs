use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::config::{Cached, cached, lower_bound, read};
use crate::constraint::{Constraint, PackageVersion};
use crate::lint::settings::pattern;
use crate::options::Version;

const MOST_GLOB_FOLDERS: usize = 10_000;
const DEFAULT_HOSTS: [&str; 3] = ["pub.dev", "pub.dartlang.org", "pub.flutter-io.cn"];

pub(crate) type Folders = HashMap<String, Option<PathBuf>>;

type Constraints = HashMap<String, Option<Constraint>>;

#[derive(Debug, Default)]
struct Section {
    constraints: Constraints,
    folders: Folders,
}

#[derive(Debug, Default)]
pub(crate) struct Pubspec {
    exists: bool,
    pub(crate) version: Option<Version>,
    name: Option<String>,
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
    versions: HashMap<String, Option<PackageVersion>>,
    folders: Folders,
    is_damaged: bool,
}

#[derive(Debug, Default)]
struct Workspace {
    folders: Folders,
    is_damaged: bool,
    constraints: HashMap<String, Vec<Option<Constraint>>>,
    overrides: Constraints,
}

impl Workspace {
    fn wants(&self, package: &str) -> Vec<Option<Constraint>> {
        match self.overrides.get(package) {
            Some(constraint) => vec![constraint.clone()],
            None => self.constraints.get(package).cloned().unwrap_or_default(),
        }
    }

    fn require(&mut self, section: &Section, open: &mut Vec<PathBuf>) {
        for (name, constraint) in &section.constraints {
            let known = self.constraints.entry(name.clone()).or_default();
            known.push(constraint.clone());
            if let Some(folder) = section.folders.get(name) {
                self.place(name, folder.as_deref(), open);
            }
        }
    }

    fn place(&mut self, name: &str, folder: Option<&Path>, open: &mut Vec<PathBuf>) {
        if !self.folders.contains_key(name) {
            _ = self
                .folders
                .insert(name.to_owned(), folder.map(Path::to_path_buf));
            open.extend(folder.map(Path::to_path_buf));
        }
    }

    fn agrees_with(&self, lock: &Lock) -> bool {
        self.constraints
            .keys()
            .chain(self.overrides.keys())
            .all(|name| {
                self.folders.contains_key(name)
                    || self.wants(name).iter().flatten().all(|wanted| {
                        let locked = lock.versions.get(name);
                        locked.is_some_and(|locked| {
                            locked.as_ref().is_none_or(|locked| wanted.allows(locked))
                        })
                    })
            })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Local {
    workspace: Workspace,
    lock: Arc<Lock>,
    is_current: bool,
    pub(crate) scope: Option<PathBuf>,
}

impl Local {
    pub(crate) fn get(&self, name: &str) -> Option<&Option<PathBuf>> {
        let folders = &self.workspace.folders;
        folders.get(name).or_else(|| self.lock.folders.get(name))
    }

    pub(crate) fn is_complete(&self) -> bool {
        !self.workspace.is_damaged && !self.lock.is_damaged
    }

    pub(crate) fn wanted(&self) -> impl Iterator<Item = &str> {
        self.workspace
            .constraints
            .keys()
            .chain(self.workspace.overrides.keys())
            .map(String::as_str)
    }

    pub(crate) fn pinned(&self, package: &str) -> Pinned {
        if self.scope.is_none() {
            return Pinned::Unknown;
        }
        let wanted = self.workspace.wants(package);
        let is_overridden = self.workspace.overrides.contains_key(package);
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
            Some(Some(locked)) if self.is_current => {
                Pinned::Fixed(Constraint::exactly(locked.clone()))
            }
            _ if self.workspace.is_damaged => Pinned::Unknown,
            _ if is_overridden => Pinned::Fixed(wanted.pop().unwrap_or_default()),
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

impl Pubspec {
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
            name: text("name").map(str::to_owned),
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
            if constraint.is_none() && source.get("sdk").is_none() {
                let folder = source.get("path").and_then(Value::as_str);
                let folder = folder.map(|path| normal(&directory.join(path)));
                _ = found.folders.insert(name.to_owned(), folder);
            }
            _ = found.constraints.insert(name.to_owned(), constraint);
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
        for (name, package) in packages.into_iter().flatten() {
            let Some(name) = name.as_str() else {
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
                    let folder = folder.map(|folder| normal(&directory.join(folder)));
                    _ = folders.insert(name.to_owned(), folder);
                    None
                }
            };
            _ = versions.insert(name.to_owned(), version);
        }
        Self {
            versions,
            folders,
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

fn folders_like(directory: &Path, glob: &str) -> Option<Vec<PathBuf>> {
    let mut found = Vec::new();
    let regex = pattern(glob.trim_end_matches('/'))?;
    let levels = if glob.contains("**") {
        usize::MAX
    } else {
        glob.trim_end_matches('/').matches('/').count()
    };
    let mut open = vec![(directory.to_path_buf(), String::new(), 0)];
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
            if path.starts_with('.') || path.contains("/.") {
                continue;
            }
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

    fn workspace(&self, root: &Path) -> Result<Workspace, String> {
        let mut workspace = Workspace::default();
        let mut members = Vec::new();
        let mut visited = HashSet::new();
        let mut open = vec![root.to_path_buf()];
        while let Some(directory) = open.pop() {
            if !visited.insert(directory.clone()) {
                continue;
            }
            let pubspec = self.pubspec(&directory)?;
            workspace.is_damaged |= pubspec.is_damaged || pubspec.are_overrides_damaged;
            if let Some(name) = &pubspec.name {
                workspace.place(name, Some(&directory), &mut Vec::new());
            }
            for member in &pubspec.members {
                if member.contains(['*', '?', '[', '{']) {
                    let members = folders_like(&directory, member);
                    workspace.is_damaged |= members.is_none();
                    open.extend(members.unwrap_or_default());
                } else {
                    open.push(normal(&directory.join(member)));
                }
            }
            members.push(pubspec);
        }
        for pubspec in &members {
            for (name, constraint) in &pubspec.overrides.constraints {
                let known = workspace.overrides.entry(name.clone());
                _ = known.or_insert_with(|| constraint.clone());
                if let Some(folder) = pubspec.overrides.folders.get(name) {
                    workspace.place(name, folder.as_deref(), &mut open);
                }
            }
        }
        for pubspec in &members {
            workspace.require(&pubspec.dependencies, &mut open);
            workspace.require(&pubspec.dev_dependencies, &mut open);
        }
        while let Some(directory) = open.pop() {
            if visited.insert(directory.clone()) {
                let pubspec = self.pubspec(&directory)?;
                workspace.is_damaged |= pubspec.is_damaged;
                workspace.require(&pubspec.dependencies, &mut open);
            }
        }
        Ok(workspace)
    }

    pub(crate) fn local(&self, directory: &Path) -> Result<Arc<Local>, String> {
        for directory in directory.ancestors() {
            if self.pubspec(directory)?.exists {
                let root = self.workspace_of(directory)?;
                return cached(&self.locals, &root, || {
                    let workspace = self.workspace(&root)?;
                    let lock = self.lock(&root)?;
                    Ok(Arc::new(Local {
                        is_current: workspace.agrees_with(&lock),
                        workspace,
                        lock,
                        scope: Some(root.clone()),
                    }))
                });
            }
        }
        Ok(Arc::default())
    }

    pub(crate) fn damaged(&self, directory: &Path) -> Result<Vec<PathBuf>, String> {
        let mut damaged = Vec::new();
        for directory in directory.ancestors() {
            let pubspec = self.pubspec(directory)?;
            if pubspec.is_damaged {
                damaged.push(directory.join("pubspec.yaml"));
            }
            if pubspec.are_overrides_damaged {
                damaged.push(directory.join("pubspec_overrides.yaml"));
            }
            if pubspec.exists {
                break;
            }
        }
        let local = self.local(directory)?;
        if let Some(root) = local.scope.as_ref().filter(|_| local.lock.is_damaged) {
            damaged.push(root.join("pubspec.lock"));
        }
        Ok(damaged)
    }
}
