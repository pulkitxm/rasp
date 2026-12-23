use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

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
pub(crate) struct Pubspec {
    exists: bool,
    pub(crate) version: Option<Version>,
    name: Option<String>,
    is_member: bool,
    members: Vec<String>,
    constraints: Constraints,
    overrides: Constraints,
    folders: Folders,
    pub(crate) is_damaged: bool,
    are_overrides_damaged: bool,
}

#[derive(Debug, Default)]
struct Lock {
    versions: HashMap<String, Option<PackageVersion>>,
    folders: Arc<Folders>,
    is_damaged: bool,
    is_complete: bool,
}

#[derive(Debug, Default)]
struct Workspace {
    folders: Arc<Folders>,
    reached: Arc<Folders>,
    is_damaged: bool,
    overridden: Arc<Folders>,
    constraints: HashMap<String, Vec<Option<Constraint>>>,
    overrides: Constraints,
}

#[derive(Debug, Default)]
pub(crate) struct Local {
    folders: Vec<Arc<Folders>>,
    pub(crate) is_complete: bool,
    pub(crate) scope: usize,
}

impl Local {
    pub(crate) fn get(&self, name: &str) -> Option<&Option<PathBuf>> {
        self.folders.iter().find_map(|folders| folders.get(name))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Projects {
    pubspecs: Cached<Result<Arc<Pubspec>, String>>,
    locks: Cached<Result<Arc<Lock>, String>>,
    workspaces: Cached<Result<Arc<Workspace>, String>>,
    scopes: Mutex<HashMap<Vec<PathBuf>, usize>>,
}

#[derive(Debug, PartialEq, Eq)]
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
        let mut found = Self {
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
            ..Self::default()
        };
        found.overrides = found.read(directory, overridden, "dependency_overrides");
        for section in ["dependencies", "dev_dependencies"] {
            for (name, constraint) in found.read(directory, pubspec, section) {
                _ = found.constraints.entry(name).or_insert(constraint);
            }
        }
        if let Some(name) = &found.name {
            _ = found
                .folders
                .insert(name.clone(), Some(directory.to_path_buf()));
        }
        found
    }

    fn read(&mut self, directory: &Path, pubspec: &Value, section: &str) -> Constraints {
        let none = Mapping::new();
        let packages = pubspec.get(section).and_then(Value::as_mapping);
        let mut constraints = Constraints::new();
        for (name, source) in packages.unwrap_or(&none) {
            let Some(name) = name.as_str() else {
                continue;
            };
            let constraint = constraint(name, source);
            let is_sdk = source.get("sdk").is_some();
            if constraint.is_none() && !is_sdk && !self.overrides.contains_key(name) {
                let folder = source.get("path").and_then(Value::as_str);
                _ = self
                    .folders
                    .entry(name.to_owned())
                    .or_insert_with(|| folder.map(|path| normal(&directory.join(path))));
            }
            _ = constraints.insert(name.to_owned(), constraint);
        }
        constraints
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
            folders: Arc::new(folders),
            is_damaged,
            is_complete: packages.is_some(),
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

    fn workspace(&self, root: &Path) -> Result<Arc<Workspace>, String> {
        cached(&self.workspaces, root, || {
            let mut folders = Folders::new();
            let mut overridden = Folders::new();
            let mut workspace = Workspace::default();
            let mut visited = HashSet::new();
            let mut open = vec![root.to_path_buf()];
            while let Some(directory) = open.pop() {
                if !visited.insert(directory.clone()) {
                    continue;
                }
                let pubspec = self.pubspec(&directory)?;
                workspace.is_damaged |= pubspec.is_damaged || pubspec.are_overrides_damaged;
                if let Some(name) = &pubspec.name {
                    _ = folders.insert(name.clone(), Some(directory.clone()));
                }
                for (name, constraint) in &pubspec.constraints {
                    let known = workspace.constraints.entry(name.clone()).or_default();
                    known.push(constraint.clone());
                }
                for (name, constraint) in &pubspec.overrides {
                    if let Some(folder) = pubspec.folders.get(name) {
                        _ = overridden.insert(name.clone(), folder.clone());
                    }
                    _ = workspace
                        .overrides
                        .entry(name.clone())
                        .or_insert_with(|| constraint.clone());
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
            }
            let mut reached = Folders::new();
            let mut open: Vec<PathBuf> = visited.iter().cloned().collect();
            open.sort();
            while let Some(directory) = open.pop() {
                for (name, folder) in &self.pubspec(&directory)?.folders {
                    if reached.contains_key(name) {
                        continue;
                    }
                    _ = reached.insert(name.clone(), folder.clone());
                    if let Some(folder) = folder
                        && visited.insert(folder.clone())
                    {
                        open.push(folder.clone());
                    }
                }
            }
            workspace.reached = Arc::new(reached);
            workspace.folders = Arc::new(folders);
            workspace.overridden = Arc::new(overridden);
            Ok(Arc::new(workspace))
        })
    }

    pub(crate) fn local(&self, directory: &Path) -> Result<Local, String> {
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        for directory in directory.ancestors() {
            if !self.pubspec(directory)?.exists {
                continue;
            }
            let root = self.workspace_of(directory)?;
            if seen.insert(root.clone()) {
                roots.push(root);
            }
        }
        let mut local = Local {
            folders: Vec::new(),
            is_complete: true,
            scope: 0,
        };
        for root in &roots {
            let workspace = self.workspace(root)?;
            let lock = self.lock(root)?;
            for folders in [
                &workspace.overridden,
                &workspace.folders,
                &workspace.reached,
                &lock.folders,
            ] {
                if !folders.is_empty() {
                    local.folders.push(Arc::clone(folders));
                }
            }
            local.is_complete &= !workspace.is_damaged && !lock.is_damaged;
        }
        let mut scopes = self.scopes.lock().unwrap_or_else(PoisonError::into_inner);
        let next = scopes.len() + 1;
        local.scope = *scopes.entry(roots).or_insert(next);
        Ok(local)
    }

    pub(crate) fn pinned(
        &self,
        directory: &Path,
        package: &str,
        damaged: &mut dyn FnMut(PathBuf),
    ) -> Result<Pinned, String> {
        let mut otherwise = Pinned::Unknown;
        for directory in directory.ancestors() {
            let pubspec = self.pubspec(directory)?;
            if !pubspec.exists {
                continue;
            }
            let root = self.workspace_of(directory)?;
            let workspace = self.workspace(&root)?;
            let lock = self.lock(&root)?;
            if pubspec.is_damaged {
                damaged(directory.join("pubspec.yaml"));
            }
            if pubspec.are_overrides_damaged {
                damaged(directory.join("pubspec_overrides.yaml"));
            }
            if lock.is_damaged {
                damaged(root.join("pubspec.lock"));
            }
            let locked = lock.versions.get(package);
            let overriding = workspace
                .overrides
                .get(package)
                .or_else(|| pubspec.overrides.get(package));
            let wanted = match overriding {
                Some(constraint) => vec![constraint.clone()],
                None => match workspace.constraints.get(package) {
                    Some(constraints) => constraints.clone(),
                    None => pubspec
                        .constraints
                        .get(package)
                        .cloned()
                        .into_iter()
                        .collect(),
                },
            };
            if wanted.is_empty() && locked.is_none() {
                if lock.is_complete {
                    otherwise = Pinned::Unlisted;
                }
                continue;
            }
            let wanted: Option<Vec<Constraint>> = wanted.into_iter().collect();
            let Some(mut wanted) = wanted else {
                return Ok(Pinned::Elsewhere);
            };
            return Ok(match locked {
                Some(None) => Pinned::Elsewhere,
                Some(Some(locked)) if wanted.iter().all(|wanted| wanted.allows(locked)) => {
                    Pinned::Fixed(Constraint::exactly(locked.clone()))
                }
                _ if pubspec.are_overrides_damaged => Pinned::Unknown,
                _ if overriding.is_some() => Pinned::Fixed(wanted.pop().unwrap_or_default()),
                _ => Pinned::To(wanted),
            });
        }
        Ok(otherwise)
    }
}
