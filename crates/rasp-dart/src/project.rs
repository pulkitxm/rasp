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
}

#[derive(Debug, Default)]
pub(crate) struct Lock {
    versions: HashMap<String, Option<PackageVersion>>,
    pub(crate) is_damaged: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Projects {
    pubspecs: Cached<Result<Arc<Pubspec>, String>>,
    locks: Cached<Result<Arc<Lock>, String>>,
    workspaces: Cached<Result<Arc<Folders>, String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pinned {
    Unknown,
    Elsewhere,
    To(Constraint),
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

fn constraint(source: &Value) -> Option<Constraint> {
    match source {
        Value::Null => Some(Constraint::default()),
        Value::Mapping(source) => {
            let is_hosted = source
                .keys()
                .all(|key| matches!(key.as_str(), Some("hosted" | "version")));
            match source.get("version") {
                _ if !is_hosted => None,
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
        let mut found = Self {
            exists: true,
            version: pubspec
                .get("environment")
                .and_then(|environment| lower_bound(environment.get("sdk")?.as_str()?)),
            name: text("name").map(str::to_owned),
            is_member: text("resolution") == Some("workspace"),
            members: pubspec
                .get("workspace")
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
                .filter_map(|member| member.as_str().map(str::to_owned))
                .collect(),
            ..Self::default()
        };
        found.overrides = found.read(directory, overrides, "dependency_overrides");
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
            let constraint = constraint(source);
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
    fn new(lock: Option<&Value>) -> Self {
        let is_damaged = lock.is_none_or(|lock| !lock.is_mapping() && !lock.is_null());
        let packages = lock
            .and_then(|lock| lock.get("packages"))
            .and_then(Value::as_mapping);
        let versions = packages
            .into_iter()
            .flatten()
            .filter_map(|(name, package)| {
                let text = |key: &str| package.get(key).and_then(Value::as_str);
                let version = text("version")
                    .filter(|_| text("source") == Some("hosted"))
                    .and_then(PackageVersion::parse);
                Some((name.as_str()?.to_owned(), version))
            })
            .collect();
        Self {
            versions,
            is_damaged,
        }
    }
}

fn parsed(content: &[u8]) -> Option<Value> {
    serde_yaml_ng::from_slice(content).ok()
}

fn folders_like(directory: &Path, glob: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(regex) = pattern(glob.trim_end_matches('/')) else {
        return found;
    };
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
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.file_name())
            .collect();
        names.sort();
        seen += names.len();
        if seen > MOST_GLOB_FOLDERS {
            break;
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
    found
}

impl Projects {
    pub(crate) fn pubspec(&self, directory: &Path) -> Result<Arc<Pubspec>, String> {
        cached(&self.pubspecs, directory, || {
            let Some(content) = read(&directory.join("pubspec.yaml"))? else {
                return Ok(Arc::default());
            };
            let pubspec = parsed(&content).unwrap_or_default();
            let overrides = read(&directory.join("pubspec_overrides.yaml"))?
                .and_then(|content| parsed(&content))
                .filter(|overrides| overrides.get("dependency_overrides").is_some());
            let overrides = overrides.as_ref().unwrap_or(&pubspec);
            Ok(Arc::new(Pubspec::new(directory, &pubspec, overrides)))
        })
    }

    fn lock(&self, directory: &Path) -> Result<Arc<Lock>, String> {
        cached(&self.locks, directory, || {
            Ok(Arc::new(match read(&directory.join("pubspec.lock"))? {
                Some(content) => Lock::new(parsed(&content).as_ref()),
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

    pub(crate) fn nearest(&self, directory: &Path) -> Result<Option<PathBuf>, String> {
        for directory in directory.ancestors() {
            if self.pubspec(directory)?.exists {
                return Ok(Some(directory.to_path_buf()));
            }
        }
        Ok(None)
    }

    fn members(&self, root: &Path) -> Result<Arc<Folders>, String> {
        cached(&self.workspaces, root, || {
            let mut folders = Folders::new();
            let mut visited = HashSet::new();
            let mut open = vec![root.to_path_buf()];
            while let Some(directory) = open.pop() {
                if !visited.insert(directory.clone()) {
                    continue;
                }
                let pubspec = self.pubspec(&directory)?;
                if let Some(name) = &pubspec.name {
                    _ = folders.insert(name.clone(), Some(directory.clone()));
                }
                for member in &pubspec.members {
                    if member.contains(['*', '?', '[', '{']) {
                        open.extend(folders_like(&directory, member));
                    } else {
                        open.push(normal(&directory.join(member)));
                    }
                }
            }
            Ok(Arc::new(folders))
        })
    }

    pub(crate) fn folders(&self, directory: &Path) -> Result<Vec<Arc<Folders>>, String> {
        let mut found = Vec::new();
        for directory in directory.ancestors() {
            let pubspec = self.pubspec(directory)?;
            if pubspec.exists {
                let root = self.workspace_of(directory)?;
                if root != directory {
                    let root = self.pubspec(&root)?;
                    let overridden = root.folders.iter();
                    let overridden =
                        overridden.filter(|(name, _)| root.overrides.contains_key(*name));
                    let overridden =
                        overridden.map(|(name, folder)| (name.clone(), folder.clone()));
                    found.push(Arc::new(overridden.collect()));
                }
                found.push(Arc::new(pubspec.folders.clone()));
                found.push(self.members(&root)?);
            }
        }
        Ok(found)
    }

    pub(crate) fn pinned(
        &self,
        directory: &Path,
        package: &str,
        damaged: &mut dyn FnMut(PathBuf),
    ) -> Result<Pinned, String> {
        for directory in directory.ancestors() {
            let pubspec = self.pubspec(directory)?;
            if !pubspec.exists {
                continue;
            }
            let root = self.workspace_of(directory)?;
            let overriding = self.pubspec(&root)?;
            let wanted = overriding
                .overrides
                .get(package)
                .or_else(|| pubspec.overrides.get(package))
                .or_else(|| pubspec.constraints.get(package));
            let lock = self.lock(&root)?;
            if lock.is_damaged {
                damaged(root.join("pubspec.lock"));
            }
            let locked = lock.versions.get(package);
            let pinned = match (wanted, locked) {
                (None, None) => continue,
                (Some(None), _) | (None, Some(None)) => Pinned::Elsewhere,
                (Some(Some(wanted)), Some(Some(locked))) if !wanted.allows(locked) => {
                    Pinned::To(wanted.clone())
                }
                (_, Some(Some(locked))) => Pinned::To(Constraint::exactly(locked.clone())),
                (Some(Some(_)), Some(None)) => Pinned::Elsewhere,
                (Some(Some(wanted)), None) => Pinned::To(wanted.clone()),
            };
            return Ok(pinned);
        }
        Ok(Pinned::Unknown)
    }
}
