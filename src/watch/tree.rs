use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result};
use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{
    Config as Debounce, DebounceEventResult, Debouncer, new_debouncer_opt,
};
use rayon::prelude::*;

use super::depends;
use super::python_files::PythonFiles;
use crate::config::Config;
use crate::engine;

const DEBOUNCE: Duration = Duration::from_millis(15);
const UNSURE_FOR: Duration = Duration::from_secs(2);
const EACH_FOLDER: bool = cfg!(any(target_os = "linux", target_os = "android"));
const IGNORE_FILES: [&str; 3] = [".gitignore", ".ignore", ".raspignore"];
const SHAPES_THE_WALK: [&str; 3] = ["package.json", "__init__.py", "pyvenv.cfg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
    changed: Option<(i64, i64)>,
    file: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy)]
struct Known {
    stamp: Option<Stamp>,
    content: Option<u128>,
}

#[cfg(unix)]
fn stamp(path: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        changed: Some((meta.ctime(), meta.ctime_nsec())),
        file: Some((meta.dev(), meta.ino())),
    })
}

#[cfg(not(unix))]
fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        changed: None,
        file: None,
    })
}

impl Stamp {
    fn settled(&self) -> bool {
        self.modified
            .is_some_and(|at| at.elapsed().is_ok_and(|age| age > UNSURE_FOR))
    }
}

fn content(path: &Path) -> Option<u128> {
    std::fs::read(path)
        .ok()
        .map(|bytes| crate::cache::content(&bytes))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Delta {
    pub(super) changed: BTreeSet<PathBuf>,
    pub(super) created: BTreeSet<PathBuf>,
    pub(super) removed: BTreeSet<PathBuf>,
}

impl Delta {
    pub(super) fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.created.is_empty() && self.removed.is_empty()
    }

    pub(super) fn present(&self) -> BTreeSet<PathBuf> {
        self.changed.union(&self.created).cloned().collect()
    }

    pub(super) fn every(&self) -> impl Iterator<Item = &PathBuf> {
        self.changed
            .iter()
            .chain(&self.created)
            .chain(&self.removed)
    }

    pub(super) fn merge(&mut self, later: Self) {
        for path in later.changed {
            if !self.created.contains(&path) {
                _ = self.changed.insert(path);
            }
        }
        for path in later.created {
            if self.removed.remove(&path) {
                _ = self.changed.insert(path);
            } else {
                _ = self.created.insert(path);
            }
        }
        for path in later.removed {
            _ = self.changed.remove(&path);
            if !self.created.remove(&path) {
                _ = self.removed.insert(path);
            }
        }
    }
}

pub(super) struct Tree {
    pub(super) root: PathBuf,
    pub(super) starts: Vec<PathBuf>,
    pub(super) config: Config,
    above: Vec<PathBuf>,
    files: BTreeMap<PathBuf, Known>,
    outside: BTreeMap<PathBuf, Known>,
    folders: BTreeSet<PathBuf>,
    debouncer: Debouncer<RecommendedWatcher>,
    pub(super) python: Arc<PythonFiles>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

fn repository(root: &Path) -> &Path {
    root.ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(root)
}

fn folders_above(root: &Path, starts: &[PathBuf]) -> Vec<PathBuf> {
    let top = repository(root);
    let above: BTreeSet<PathBuf> = starts
        .iter()
        .flat_map(|start| start.ancestors().skip(1))
        .filter(|folder| folder.starts_with(top))
        .map(Path::to_path_buf)
        .collect();
    above
        .into_iter()
        .filter(|folder| !starts.iter().any(|start| folder.starts_with(start)))
        .chain(Some(top.join(".git/info")).filter(|info| info.is_dir()))
        .collect()
}

pub(super) fn shapes_the_walk(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    IGNORE_FILES.contains(&name)
        || SHAPES_THE_WALK.contains(&name)
        || crate::config::is_config_name(name, false)
        || is_exclude(path)
}

pub(super) fn is_exclude(path: &Path) -> bool {
    path.ends_with(".git/info/exclude")
}

fn explain(error: notify_debouncer_mini::notify::Error, folder: &Path) -> anyhow::Error {
    let full = matches!(
        error.kind,
        notify_debouncer_mini::notify::ErrorKind::MaxFilesWatch
    );
    let error = anyhow::Error::new(error).context(format!("cannot watch {}", folder.display()));
    if full {
        error.context(
            "the system allows no more watched folders; raise fs.inotify.max_user_watches with sysctl, or give rasp watch fewer folders",
        )
    } else {
        error
    }
}

fn is_denied(error: &notify_debouncer_mini::notify::Error) -> bool {
    matches!(
        &error.kind,
        notify_debouncer_mini::notify::ErrorKind::Io(error)
            if error.kind() == std::io::ErrorKind::PermissionDenied
    )
}

impl Tree {
    pub(super) fn open(
        root: PathBuf,
        starts: Vec<PathBuf>,
        config: Config,
        send: impl FnMut(DebounceEventResult) + Send + 'static,
    ) -> Result<Self> {
        let debouncer = new_debouncer_opt(Debounce::default().with_timeout(DEBOUNCE), send)
            .context("cannot watch for changes")?;
        let mut tree = Self {
            above: folders_above(&root, &starts),
            root,
            starts,
            config,
            files: BTreeMap::new(),
            outside: BTreeMap::new(),
            folders: BTreeSet::new(),
            debouncer,
            python: Arc::default(),
        };
        for folder in tree.above.clone() {
            tree.watch(&folder, RecursiveMode::NonRecursive)?;
        }
        if !EACH_FOLDER {
            for start in tree.starts.clone() {
                tree.watch(&start, RecursiveMode::Recursive)?;
            }
        }
        drop(tree.update(&BTreeSet::new(), true)?);
        Ok(tree)
    }

    fn watch(&mut self, folder: &Path, mode: RecursiveMode) -> Result<()> {
        match self.debouncer.watcher().watch(folder, mode) {
            Err(error) if !folder.exists() || is_denied(&error) => Ok(()),
            result => result.map_err(|error| explain(error, folder)),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.files.len()
    }

    pub(super) fn names(&self) -> BTreeSet<String> {
        self.files.keys().map(|path| self.relative(path)).collect()
    }

    pub(super) fn relative(&self, path: &Path) -> String {
        engine::relative(&self.root, path)
    }

    pub(super) fn content(&self, path: &Path) -> Option<u128> {
        self.files.get(path).and_then(|known| known.content)
    }

    pub(super) fn reread(&mut self, paths: &BTreeSet<PathBuf>) {
        for path in paths {
            if let Some(known) = self.files.get_mut(path) {
                known.stamp = stamp(path);
                known.content = content(path);
            }
        }
    }

    fn list(&mut self, within: &[PathBuf]) -> Result<Vec<PathBuf>> {
        loop {
            let entries =
                engine::walk_with(&self.starts, within, true, true, self.config.files.vendored);
            let new: Vec<PathBuf> = if EACH_FOLDER {
                entries
                    .iter()
                    .filter(|entry| entry.is_dir)
                    .map(|entry| &entry.path)
                    .chain(self.starts.iter().filter(|start| start.is_dir()))
                    .filter(|folder| !self.folders.contains(*folder))
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            if new.is_empty() {
                return engine::kept_files(&self.root, entries, &self.config);
            }
            for folder in new {
                self.watch(&folder, RecursiveMode::NonRecursive)?;
                _ = self.folders.insert(folder);
            }
        }
    }

    fn drop_folders(&mut self, path: &Path) {
        let gone: Vec<PathBuf> = beneath(&self.folders, path).cloned().collect();
        for folder in gone {
            drop(self.debouncer.watcher().unwatch(&folder));
            _ = self.folders.remove(&folder);
        }
    }

    fn is_noise(&self, path: &Path) -> bool {
        let is_folder = self.folders.contains(path) || path.is_dir();
        (path
            .strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .any(|part| part.as_os_str() == ".git")
            && !is_exclude(path))
            || (is_folder && self.above.iter().any(|above| above == path))
    }

    pub(super) fn update(&mut self, paths: &BTreeSet<PathBuf>, everything: bool) -> Result<Delta> {
        let paths: Vec<PathBuf> = paths
            .iter()
            .filter(|path| !self.is_noise(path))
            .cloned()
            .collect();
        if paths.is_empty() && !everything {
            return Ok(Delta::default());
        }
        if everything {
            for folder in std::mem::take(&mut self.folders) {
                drop(self.debouncer.watcher().unwatch(&folder));
            }
        }
        let everything = everything || paths.iter().any(|path| shapes_the_walk(path));
        for path in &paths {
            if self.folders.contains(path) {
                self.drop_folders(path);
            }
        }
        let within = if everything { &[][..] } else { &paths };
        let present: BTreeSet<PathBuf> = self.list(within)?.into_iter().collect();
        let removed: BTreeSet<PathBuf> = if everything {
            self.files
                .keys()
                .filter(|file| !present.contains(*file))
                .cloned()
                .collect()
        } else {
            paths
                .iter()
                .flat_map(|path| {
                    self.files
                        .range(path.clone()..)
                        .map(|(file, _)| file)
                        .take_while(move |file| file.starts_with(path))
                })
                .filter(|file| !present.contains(*file))
                .cloned()
                .collect()
        };
        let mut delta = Delta {
            removed,
            ..Delta::default()
        };
        for file in &delta.removed {
            _ = self.files.remove(file);
        }
        let first = self.files.is_empty();
        let named: BTreeSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let looked: Vec<(PathBuf, Known)> = present
            .into_par_iter()
            .filter_map(|file| {
                let known = self.files.get(&file).copied();
                match look(&file, known, named.contains(file.as_path()), !first) {
                    Look::Now(now) => Some((file, now)),
                    Look::Same | Look::Gone => None,
                }
            })
            .collect();
        for (file, now) in looked {
            let known = self.files.insert(file.clone(), now);
            match known {
                None => _ = delta.created.insert(file),
                Some(known) if known.content.is_some() && known.content == now.content => {}
                Some(_) => _ = delta.changed.insert(file),
            }
        }
        self.look_outside(&mut delta);
        self.python.follow(
            &self.root,
            &delta,
            self.files.keys().chain(self.outside.keys()),
        );
        Ok(delta)
    }

    fn look_outside(&mut self, delta: &mut Delta) {
        let mut found: BTreeSet<PathBuf> = BTreeSet::new();
        for folder in &self.above {
            let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
            found.extend(
                entries
                    .map(|entry| entry.path())
                    .filter(|path| shapes_the_walk(path) || depends::is_config(path))
                    .filter(|path| path.is_file()),
            );
        }
        for path in self.outside.keys().filter(|path| !found.contains(*path)) {
            _ = delta.removed.insert(path.clone());
        }
        self.outside.retain(|path, _| found.contains(path));
        for path in found {
            let known = self.outside.get(&path).copied();
            let Look::Now(now) = look(&path, known, true, true) else {
                continue;
            };
            let changed = known.is_none_or(|known| known.content != now.content);
            _ = self.outside.insert(path.clone(), now);
            if changed && known.is_some() {
                _ = delta.changed.insert(path);
            } else if changed {
                _ = delta.created.insert(path);
            }
        }
    }

    pub(super) fn is_watched(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }
}

fn beneath<'a>(set: &'a BTreeSet<PathBuf>, path: &'a Path) -> impl Iterator<Item = &'a PathBuf> {
    set.range(path.to_path_buf()..)
        .take_while(move |inner| inner.starts_with(path))
}

enum Look {
    Same,
    Gone,
    Now(Known),
}

fn look(path: &Path, known: Option<Known>, named: bool, read: bool) -> Look {
    let now = stamp(path);
    if let Some(known) = known
        && known.stamp == now
        && (!named || now.is_some_and(|now| now.settled()))
    {
        return Look::Same;
    }
    now.map_or(Look::Gone, |now| {
        let large = now.len > crate::skipped::MAX_BYTES;
        Look::Now(Known {
            stamp: Some(now),
            content: (read && !large).then(|| content(path)).flatten(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> BTreeSet<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    fn delta(changed: &[&str], created: &[&str], removed: &[&str]) -> Delta {
        Delta {
            changed: paths(changed),
            created: paths(created),
            removed: paths(removed),
        }
    }

    #[test]
    fn queued_changes_add_up_to_what_happened_since_the_last_run() {
        let mut queued = delta(&["a"], &["b", "c"], &["d", "e"]);
        queued.merge(delta(&["b", "f"], &["d"], &["a", "c"]));
        assert_eq!(queued, delta(&["d", "f"], &["b"], &["a", "e"]));
    }
}
