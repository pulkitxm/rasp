use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result};
use notify::RecursiveMode;
use notify_debouncer_mini::{
    Config as Debounce, DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer_opt,
};
use rayon::prelude::*;

use super::depends;
use super::own::{Text, Texts};
use super::python_files::PythonFiles;
use super::writers::{self, Listening};
use crate::config;
use crate::engine;

const DEBOUNCE: Duration = Duration::from_millis(15);
const RECENT_FOR: Duration = Duration::from_secs(60);
const ONE_TICK: Duration = Duration::from_millis(20);
const UNSURE_FOR: Duration = Duration::from_secs(2);
const EACH_FOLDER: bool = cfg!(all(
    any(target_os = "linux", target_os = "android"),
    not(test)
));
const MOST_HOPS: usize = 40;
const MOST_PRINTED: usize = 4;
const END_OF_AN_OUTPUT: u64 = 64 * 1024;
const IGNORE_FILES: [&str; 3] = [".gitignore", ".ignore", ".raspignore"];
const DRAFTS: [&str; 5] = ["tmp", "swp", "swx", "swo", "bak"];
const SHAPES_THE_WALK: [&str; 3] = ["package.json", "__init__.py", "pyvenv.cfg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) len: u64,
    modified: Option<SystemTime>,
    changed: Option<(i64, i64)>,
    file: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy)]
struct Known {
    stamp: Option<Stamp>,
    content: Option<u128>,
    is_from_before: bool,
    is_forgotten: bool,
}

#[cfg(not(windows))]
pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|meta| stamp_of(&meta))
}

#[cfg(windows)]
pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    let Ok(open) = winapi_util::Handle::from_path_any(path) else {
        return std::fs::metadata(path).ok().map(|meta| stamp_of(&meta));
    };
    let stamp = open.as_file().metadata().ok().map(|meta| stamp_of(&meta))?;
    let file = winapi_util::file::information(&open).ok();
    let file = file.map(|info| (info.volume_serial_number(), info.file_index()));
    Some(Stamp { file, ..stamp })
}

#[cfg(unix)]
fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt as _;
    Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        changed: Some((meta.ctime(), meta.ctime_nsec())),
        file: Some((meta.dev(), meta.ino())),
    }
}

#[cfg(not(unix))]
fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        changed: None,
        file: None,
    }
}

#[cfg(unix)]
fn standard_output() -> Vec<Stamp> {
    use std::os::fd::AsFd as _;
    let (out, err) = (std::io::stdout(), std::io::stderr());
    [out.as_fd(), err.as_fd()]
        .into_iter()
        .filter_map(|output| {
            let file = std::fs::File::from(output.try_clone_to_owned().ok()?);
            file.metadata().ok()
        })
        .filter(std::fs::Metadata::is_file)
        .map(|meta| stamp_of(&meta))
        .collect()
}

#[cfg(not(unix))]
const fn standard_output() -> Vec<Stamp> {
    Vec::new()
}

impl Known {
    fn holds_the_same(&self, other: &Self) -> bool {
        match (self.content, other.content) {
            _ if self.is_forgotten => false,
            (None, None) => self
                .stamp
                .zip(other.stamp)
                .is_some_and(|(one, two)| one.is_same_file(&two)),
            (one, two) => one == two,
        }
    }

    fn file(&self) -> Option<(u64, u64)> {
        self.stamp?.file
    }

    fn departs(&self) -> Option<Identity> {
        self.stamp
            .filter(|stamp| self.is_from_before || stamp.settled())
            .map(|stamp| stamp.identity())
    }
}

type Folder = (Option<(u64, u64)>, Option<SystemTime>);

fn folder_at(path: &Path) -> Folder {
    let created = std::fs::metadata(path).and_then(|meta| meta.created());
    (file_at(path), created.ok())
}

pub(super) type Identity = (Option<(u64, u64)>, u64, Option<SystemTime>);

pub(super) fn has_changed_since(path: &Path, time: SystemTime) -> bool {
    let time = time.checked_sub(ONE_TICK).unwrap_or(time);
    stamp(path).is_some_and(|stamp| {
        stamp.modified.is_none_or(|at| at >= time) || stamp.changed_after(time)
    })
}

fn has_moved_here(folder: &Path) -> bool {
    folder.is_dir()
        && stamp(folder)
            .is_some_and(|stamp| stamp.modified.is_some_and(|at| stamp.changed_after(at)))
}

pub(super) fn is_one_of(path: &Path, files: &BTreeSet<Identity>) -> bool {
    stamp(path).is_some_and(|stamp| stamp.file.is_some() && files.contains(&stamp.identity()))
}

fn is_same(one: &Path, two: &Path) -> bool {
    one.as_os_str() == two.as_os_str()
}

fn file_at(path: &Path) -> Option<(u64, u64)> {
    stamp(path)?.file
}

impl Stamp {
    const fn identity(&self) -> Identity {
        (self.file, self.len, self.modified)
    }

    pub(super) fn are_same(one: Option<Self>, two: Option<Self>) -> bool {
        one.is_none() && two.is_none()
            || one
                .zip(two)
                .is_some_and(|(one, two)| one.is_same_file(&two))
    }

    fn changed_at(&self) -> Option<SystemTime> {
        let (seconds, nanos) = self.changed?;
        let since = Duration::new(seconds.try_into().ok()?, nanos.try_into().ok()?);
        SystemTime::UNIX_EPOCH.checked_add(since)
    }

    fn changed_after(&self, time: SystemTime) -> bool {
        self.changed_at().is_some_and(|at| at > time)
    }

    fn is_same_file(&self, other: &Self) -> bool {
        self.len == other.len && self.modified == other.modified && self.file == other.file
    }

    fn settled(&self) -> bool {
        self.modified
            .is_some_and(|at| at.elapsed().is_ok_and(|age| age > UNSURE_FOR))
    }
}

fn content(path: &Path) -> Option<u128> {
    rasp_write::read(path)
        .ok()
        .map(|bytes| crate::cache::content(&bytes))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Delta {
    pub(super) changed: BTreeSet<PathBuf>,
    pub(super) created: BTreeSet<PathBuf>,
    pub(super) removed: BTreeSet<PathBuf>,
    pub(super) unseen: BTreeSet<PathBuf>,
}

impl Delta {
    pub(super) fn is_empty(&self) -> bool {
        self.unseen.is_empty() && self.is_only_unseen()
    }

    pub(super) fn is_only_unseen(&self) -> bool {
        self.changed.is_empty() && self.created.is_empty() && self.removed.is_empty()
    }

    pub(super) fn present(&self) -> BTreeSet<PathBuf> {
        let written = self.changed.iter().chain(&self.created);
        written.chain(&self.unseen).cloned().collect()
    }

    fn names(&self, path: &Path) -> bool {
        [&self.changed, &self.created, &self.removed, &self.unseen]
            .iter()
            .any(|paths| paths.contains(path))
    }

    pub(super) fn may_have_come_or_gone(&self, path: &Path) -> bool {
        !self.changed.contains(path) || self.unseen.contains(path)
    }

    pub(super) fn every(&self) -> impl Iterator<Item = &PathBuf> {
        self.changed
            .iter()
            .chain(&self.created)
            .chain(&self.removed)
            .chain(&self.unseen)
    }

    pub(super) fn merge(&mut self, later: Self) {
        self.unseen.extend(later.unseen);
        for path in later.changed {
            if !self.created.contains(&path) {
                _ = self.changed.insert(path);
            }
        }
        for path in later.created {
            if self.removed.remove(&path) {
                _ = self.unseen.insert(path.clone());
                _ = self.changed.insert(path);
            } else {
                _ = self.created.insert(path);
            }
        }
        for path in later.removed {
            _ = self.changed.remove(&path);
            if self.created.remove(&path) {
                _ = self.unseen.insert(path);
            } else {
                _ = self.removed.insert(path);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Compared {
    pub(super) unlisted: Vec<PathBuf>,
    pub(super) unknown: Vec<PathBuf>,
    pub(super) new_names: Vec<PathBuf>,
}

pub(super) struct Tree {
    pub(super) root: PathBuf,
    pub(super) starts: Vec<PathBuf>,
    pub(super) configs: Arc<config::Tree>,
    above: Vec<PathBuf>,
    files: BTreeMap<PathBuf, Known>,
    outside: BTreeMap<PathBuf, Known>,
    ignored: BTreeMap<PathBuf, Known>,
    linked: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    departed: BTreeSet<Identity>,
    opened: Option<SystemTime>,
    last_lines: VecDeque<String>,
    output_files: BTreeSet<PathBuf>,
    standard_output: Vec<Stamp>,
    just_left_out: Vec<PathBuf>,
    passed_folders: BTreeSet<PathBuf>,
    old_names: BTreeSet<PathBuf>,
    glimpsed: BTreeSet<PathBuf>,
    was_elsewhere: bool,
    folders: BTreeMap<PathBuf, Folder>,
    looks: [SystemTime; 2],
    debouncer: Debouncer<Listening>,
    pub(super) python: Arc<PythonFiles>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

fn route(link: &Path) -> BTreeSet<PathBuf> {
    let mut route: BTreeSet<PathBuf> = link.canonicalize().into_iter().collect();
    let mut hops = 0;
    let mut left: Vec<PathBuf> = vec![link.to_path_buf()];
    let mut at = PathBuf::new();
    while let Some(next) = left.pop() {
        for (index, part) in next.components().enumerate() {
            if part == Component::ParentDir {
                _ = at.pop();
                continue;
            }
            at.push(part);
            let Ok(target) = std::fs::read_link(&at) else {
                continue;
            };
            _ = route.insert(at.clone());
            hops += 1;
            if hops > MOST_HOPS {
                return route;
            }
            _ = at.pop();
            left.push(next.components().skip(index + 1).collect());
            left.push(target);
            break;
        }
    }
    _ = route.insert(at);
    route
}

fn configs_in(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = rasp_write::list(folder).unwrap_or_default();
    entries
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| shapes_the_walk(path) || depends::is_config(path))
}

fn holds_a_config(folder: &Path) -> bool {
    configs_in(folder).next().is_some()
}

fn folders_above(root: &Path, starts: &[PathBuf]) -> Vec<PathBuf> {
    let top = root
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(root);
    let info = Some(top.join(".git/info")).filter(|info| info.is_dir());
    let above: BTreeSet<PathBuf> = starts
        .iter()
        .flat_map(|start| start.ancestors().skip(1))
        .filter(|folder| {
            cfg!(not(target_os = "macos")) || folder.starts_with(top) || holds_a_config(folder)
        })
        .map(Path::to_path_buf)
        .collect();
    above
        .into_iter()
        .filter(|folder| !starts.iter().any(|start| folder.starts_with(start)))
        .chain(info)
        .collect()
}

fn matters(path: &Path, starts: &[PathBuf], above: &[PathBuf]) -> bool {
    starts
        .iter()
        .any(|start| path.starts_with(start) || start.starts_with(path))
        || shapes_the_walk(path)
        || depends::is_config(path)
        || !path
            .parent()
            .is_some_and(|parent| above.iter().any(|folder| folder == parent))
}

pub(super) fn shapes_the_walk(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    IGNORE_FILES.contains(&name)
        || SHAPES_THE_WALK.contains(&name)
        || super::is_rasp_config(name)
        || is_exclude(path)
}

pub(super) fn ignores(path: &Path) -> bool {
    is_exclude(path)
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| IGNORE_FILES.contains(&name) || super::is_rasp_config(name))
}

pub(super) fn is_exclude(path: &Path) -> bool {
    path.ends_with(".git/info/exclude")
}

fn explain(error: notify::Error, folder: &Path) -> anyhow::Error {
    let full = matches!(error.kind, notify::ErrorKind::MaxFilesWatch);
    let error = anyhow::Error::new(error).context(format!("cannot watch {}", folder.display()));
    if full {
        error.context(
            "the system allows no more watched folders; raise fs.inotify.max_user_watches with sysctl, or give rasp watch fewer folders",
        )
    } else {
        error
    }
}

fn is_denied(error: &notify::Error) -> bool {
    matches!(
        &error.kind,
        notify::ErrorKind::Io(error)
            if error.kind() == std::io::ErrorKind::PermissionDenied
    )
}

impl Tree {
    pub(super) fn open(
        root: PathBuf,
        starts: Vec<PathBuf>,
        configs: Arc<config::Tree>,
        mut send: impl FnMut(DebounceEventResult) + Send + 'static,
    ) -> Result<Self> {
        let above = folders_above(&root, &starts);
        let (within, around) = (starts.clone(), above.clone());
        let only_what_matters = move |mut result: DebounceEventResult| {
            if let Ok(DebouncedEventBatch::Events(events)) = &mut result {
                events.retain(|event| {
                    let matters = matters(&event.path, &within, &around);
                    if !matters {
                        writers::forget_name(&event.path);
                    }
                    matters
                });
                if events.is_empty() {
                    return;
                }
            }
            send(result);
        };
        let debounce = Debounce::default().with_timeout(DEBOUNCE);
        let debouncer =
            new_debouncer_opt(debounce, only_what_matters).context("cannot watch for changes")?;
        let mut tree = Self {
            above,
            root,
            starts,
            configs,
            files: BTreeMap::new(),
            outside: BTreeMap::new(),
            ignored: BTreeMap::new(),
            linked: BTreeMap::new(),
            departed: BTreeSet::new(),
            opened: None,
            last_lines: VecDeque::new(),
            output_files: BTreeSet::new(),
            standard_output: standard_output(),
            just_left_out: Vec::new(),
            passed_folders: BTreeSet::new(),
            old_names: BTreeSet::new(),
            glimpsed: BTreeSet::new(),
            was_elsewhere: false,
            folders: BTreeMap::new(),
            looks: [SystemTime::now(); 2],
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
        let opened = SystemTime::now();
        drop(tree.update(&BTreeSet::new(), true)?);
        tree.opened = Some(opened);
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

    fn text(&self, path: &Path) -> Option<Text> {
        let known = self.files.get(path)?;
        Some(Text {
            content: known.content?,
            stamp: known.stamp,
        })
    }

    pub(super) fn all_but(&self, paths: &BTreeSet<PathBuf>) -> BTreeSet<Identity> {
        self.files
            .iter()
            .filter(|(path, _)| !paths.contains(*path))
            .filter_map(|(_, known)| known.stamp.map(|stamp| stamp.identity()))
            .collect()
    }

    pub(super) fn is_moved(&self, path: &Path) -> bool {
        let stamp = self.files.get(path).and_then(|known| known.stamp);
        stamp.is_some_and(|stamp| self.departed.contains(&stamp.identity()))
    }

    pub(super) fn is_recent(&self, path: &Path) -> bool {
        let stamp = self.files.get(path).and_then(|known| known.stamp);
        let modified = stamp.and_then(|stamp| stamp.modified);
        !self.is_moved(path)
            && !self.is_older_than_the_watch(stamp)
            && modified.is_none_or(|at| {
                self.is_after_the_last_look(at) || at.elapsed().unwrap_or_default() < RECENT_FOR
            })
    }

    fn is_older_than_the_watch(&self, stamp: Option<Stamp>) -> bool {
        let modified = stamp.and_then(|stamp| stamp.modified);
        modified
            .zip(self.opened)
            .is_some_and(|(at, opened)| at + ONE_TICK < opened)
    }

    fn is_after_the_last_look(&self, at: SystemTime) -> bool {
        at + UNSURE_FOR >= self.looks[0]
    }

    pub(super) fn is_new(&self, path: &Path) -> bool {
        let stamp = self.files.get(path).and_then(|known| known.stamp);
        stamp
            .and_then(|stamp| stamp.changed_at().or(stamp.modified))
            .is_none_or(|at| self.is_after_the_last_look(at))
    }

    pub(super) fn reread(&mut self, paths: &BTreeSet<PathBuf>) -> Texts {
        let mut texts = Texts::new();
        for path in paths {
            if let Some(known) = self.files.get_mut(path)
                && let Some(stamp) = stamp(path)
            {
                known.stamp = Some(stamp);
                known.is_forgotten = false;
                known.content = content(path);
                texts.extend(self.text(path).map(|text| (path.clone(), text)));
            }
        }
        texts
    }

    fn list(&mut self, within: &[PathBuf]) -> Result<Vec<PathBuf>> {
        let vendored = self.configs.home(&self.root)?.config.files.vendored;
        loop {
            let entries = engine::walk_with(&self.starts, within, true, true, vendored);
            let new: Vec<PathBuf> = entries
                .iter()
                .filter(|entry| entry.is_dir)
                .map(|entry| &entry.path)
                .chain(self.starts.iter().filter(|start| start.is_dir()))
                .filter(|folder| !self.folders.contains_key(*folder))
                .cloned()
                .collect();
            let links: Vec<PathBuf> = new
                .par_iter()
                .flat_map_iter(|folder| configs_in(folder))
                .filter(|path| path.is_symlink())
                .collect();
            self.linked
                .extend(links.into_iter().map(|link| (link.clone(), route(&link))));
            if new.is_empty() || !EACH_FOLDER {
                self.know(new);
                let mut files = engine::listed(&self.root, entries, &self.configs);
                files.retain(|file| !self.output_files.contains(file));
                return Ok(files);
            }
            for folder in new {
                self.watch(&folder, RecursiveMode::NonRecursive)?;
                self.know(vec![folder]);
            }
        }
    }

    fn know(&mut self, folders: Vec<PathBuf>) {
        let folders = folders.into_iter().map(|path| {
            let folder = folder_at(&path);
            (path, folder)
        });
        self.folders.extend(folders);
    }

    fn unwatch(&mut self, folder: &Path) {
        if EACH_FOLDER {
            drop(self.debouncer.watcher().unwatch(folder));
        }
    }

    fn drop_folders(&mut self, path: &Path) {
        let gone: Vec<PathBuf> = beneath(&self.folders, path).cloned().collect();
        for folder in gone {
            self.unwatch(&folder);
            _ = self.folders.remove(&folder);
        }
    }

    fn is_noise(&self, path: &Path) -> bool {
        let is_folder = self.folders.contains_key(path) || path.is_dir();
        (path
            .strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .any(|part| part.as_os_str() == ".git")
            && !is_exclude(path))
            || (is_folder && self.above.iter().any(|above| above == path))
    }

    fn links_to(&mut self, paths: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
        let is_new = |path: &&PathBuf| {
            (depends::is_config(path) || shapes_the_walk(path)) && path.is_symlink()
        };
        let mut touched: BTreeSet<PathBuf> = paths.iter().filter(is_new).cloned().collect();
        let passes = |at: &PathBuf| at.ancestors().any(|folder| paths.contains(folder));
        let led_there = self
            .linked
            .iter()
            .filter(|(_, route)| route.iter().any(passes))
            .map(|(link, _)| link.clone());
        touched.extend(led_there);
        for link in &touched {
            if link.is_symlink() {
                drop(self.linked.insert(link.clone(), route(link)));
            } else {
                drop(self.linked.remove(link));
            }
        }
        touched.retain(|link| !paths.contains(link));
        touched.into_iter().collect()
    }

    pub(super) fn update(&mut self, paths: &BTreeSet<PathBuf>, everything: bool) -> Result<Delta> {
        let moved = writers::that_came_or_went(paths);
        let links = self.links_to(paths);
        let paths: Vec<PathBuf> = paths
            .iter()
            .filter(|path| !self.is_noise(path))
            .cloned()
            .chain(links)
            .collect();
        if paths.is_empty() && !everything {
            return Ok(Delta::default());
        }
        self.looks = [self.looks[1], SystemTime::now()];
        if everything {
            for folder in std::mem::take(&mut self.folders).into_keys() {
                self.unwatch(&folder);
            }
        }
        let everything = everything || paths.iter().any(|path| shapes_the_walk(path));
        let moved_folders: Vec<&PathBuf> = moved
            .keys()
            .filter(|path| self.folders.contains_key(*path))
            .collect();
        for path in &paths {
            if self.folders.contains_key(path) {
                self.drop_folders(path);
            }
        }
        let mut outputs = std::mem::take(&mut self.output_files);
        outputs.retain(|path| !paths.contains(path) || self.holds_what_was_printed(path));
        self.output_files = outputs;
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
                .flat_map(|path| beneath(&self.files, path))
                .filter(|file| !present.contains(*file))
                .cloned()
                .collect()
        };
        let mut delta = Delta {
            removed,
            ..Delta::default()
        };
        for file in &delta.removed {
            let known = self.files.remove(file);
            self.departed
                .extend(known.and_then(|known| known.departs()));
        }
        let named: BTreeSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let looked: Vec<(PathBuf, Known)> = present
            .into_par_iter()
            .filter_map(|file| {
                let known = self.files.get(&file).copied();
                match look(&file, known, everything || named.contains(file.as_path())) {
                    Look::Now(now) => Some((file, now)),
                    Look::Same | Look::Gone => None,
                }
            })
            .collect();
        self.find_old_names(&paths, &looked);
        for (file, mut now) in looked {
            if self.holds_what_was_printed(&file) {
                if self.files.remove(&file).is_some() {
                    _ = delta.removed.insert(file.clone());
                }
                _ = self.output_files.insert(file.clone());
                self.just_left_out.push(file);
                continue;
            }
            let known = self.files.get(&file).copied();
            now.is_from_before = match known {
                Some(known) => known.is_from_before && known.holds_the_same(&now),
                None => self.opened.is_none(),
            };
            _ = self.files.insert(file.clone(), now);
            if let Some(known) = known.filter(|known| known.file() != now.file()) {
                self.departed.extend(known.departs());
                if self.is_older_than_the_watch(now.stamp) {
                    self.departed
                        .extend(now.stamp.map(|stamp| stamp.identity()));
                }
            }
            match known {
                None => _ = delta.created.insert(file),
                Some(known) if known.holds_the_same(&now) => {
                    if known.stamp != now.stamp {
                        _ = delta.unseen.insert(file);
                    }
                }
                Some(_) => _ = delta.changed.insert(file),
            }
        }
        if everything
            || paths.iter().any(|path| {
                self.above
                    .iter()
                    .any(|above| path.parent() == Some(above) || path == above)
            })
        {
            self.look_outside(&mut delta);
        }
        self.look_at_ignored_configs(&paths, &mut delta);
        self.doubt_what_moved(&moved, &moved_folders, &mut delta);
        self.doubt_what_was_glimpsed(&paths, everything, &mut delta);
        self.python.follow(
            &self.root,
            &delta,
            self.files.keys().chain(self.outside.keys()),
        );
        Ok(delta)
    }

    fn doubt_what_moved(
        &mut self,
        moved: &BTreeMap<PathBuf, bool>,
        folders: &[&PathBuf],
        delta: &mut Delta,
    ) {
        for folder in folders {
            let same = beneath(&self.files, folder)
                .filter(|file| !delta.created.contains(*file) && !delta.changed.contains(*file));
            let same: Vec<PathBuf> = same.cloned().collect();
            delta.unseen.extend(same);
        }
        for (path, may_be_folder) in moved {
            if self.is_noise(path) || delta.names(path) {
                continue;
            }
            if let Some(known) = self.files.get(path) {
                if known.stamp.is_some_and(|stamp| stamp.changed.is_none()) {
                    _ = delta.unseen.insert(path.clone());
                }
                continue;
            }
            if leads_elsewhere(path) && self.would_be_listed(path) {
                _ = delta.unseen.insert(path.clone());
                continue;
            }
            if path.symlink_metadata().is_ok()
                || depends::is_made_by_a_linter(path)
                || is_a_draft(path)
                || !self.would_be_listed(path)
            {
                continue;
            }
            if has_plain_extension(path) || depends::is_linted(path) {
                _ = delta.unseen.insert(path.clone());
            } else if *may_be_folder {
                _ = delta.unseen.insert(path.clone());
                _ = self.passed_folders.insert(path.clone());
            }
        }
    }

    fn doubt_what_was_glimpsed(&mut self, named: &[PathBuf], everything: bool, delta: &mut Delta) {
        self.was_elsewhere = named.iter().any(|path| {
            let folder = path.parent();
            !self.folders.contains_key(path)
                && folder.is_some_and(|folder| self.folders.contains_key(folder))
                && has_moved_here(path)
        });
        let named: BTreeSet<&Path> = named.iter().map(PathBuf::as_path).collect();
        let told = |path: &PathBuf| everything || path.ancestors().any(|at| named.contains(at));
        let glimpsed = self.glimpsed.extract_if(.., |path| told(path));
        let unknown: Vec<PathBuf> = glimpsed
            .filter(|path| !self.files.contains_key(path) && !delta.names(path))
            .collect();
        delta.unseen.extend(unknown);
    }

    fn find_old_names(&mut self, named: &[PathBuf], looked: &[(PathBuf, Known)]) {
        if self.opened.is_none() {
            return;
        }
        let elsewhere = named
            .iter()
            .filter(|path| !self.files.contains_key(*path))
            .filter_map(|path| file_at(path));
        let new: BTreeSet<(u64, u64)> = looked
            .iter()
            .filter(|(file, now)| self.files.get(file).and_then(Known::file) != now.file())
            .filter_map(|(_, now)| now.file())
            .chain(elsewhere)
            .collect();
        if new.is_empty() {
            return;
        }
        for (path, known) in &self.files {
            let has_moved = known
                .file()
                .is_some_and(|file| new.contains(&file) && file_at(path) != Some(file));
            if has_moved {
                _ = self.old_names.insert(path.clone());
                self.departed.extend(known.departs());
            }
        }
        for (path, (folder, _)) in &self.folders {
            if folder.is_some_and(|folder| new.contains(&folder) && file_at(path) != Some(folder)) {
                _ = self.old_names.insert(path.clone());
            }
        }
    }

    fn would_be_listed(&self, path: &Path) -> bool {
        path.ancestors()
            .skip(1)
            .find(|folder| folder.exists())
            .is_some_and(|folder| self.folders.contains_key(folder))
    }

    pub(super) fn take_passed_folders(&mut self) -> BTreeSet<PathBuf> {
        std::mem::take(&mut self.passed_folders)
    }

    pub(super) const fn was_elsewhere(&mut self) -> bool {
        std::mem::replace(&mut self.was_elsewhere, false)
    }

    pub(super) fn within<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = &'a PathBuf> {
        beneath(&self.files, path)
    }

    pub(super) fn compare(&self, listed: Vec<PathBuf>) -> Compared {
        let mut compared = Compared::default();
        let mut known = self.files.keys().peekable();
        for path in listed {
            while let Some(missing) =
                known.next_if(|known| !is_same(known, &path) && **known < path)
            {
                compared.unlisted.push(missing.clone());
            }
            if known.next_if(|known| is_same(known, &path)).is_none()
                && !self.output_files.contains(&path)
            {
                compared.unknown.push(path);
            }
        }
        compared.unlisted.extend(known.cloned());
        compared
            .unlisted
            .retain(|path| path.symlink_metadata().is_err());
        compared.new_names = self.new_names(&compared);
        compared
    }

    fn new_names(&self, compared: &Compared) -> Vec<PathBuf> {
        let file = |path| self.files.get(path).and_then(Known::file);
        let gone: BTreeSet<(u64, u64)> = compared.unlisted.iter().filter_map(file).collect();
        if gone.is_empty() {
            return Vec::new();
        }
        let is_moved = |path: &&PathBuf| file_at(path).is_some_and(|file| gone.contains(&file));
        compared.unknown.iter().filter(is_moved).cloned().collect()
    }

    pub(super) fn never_known(
        &mut self,
        seen: impl IntoIterator<Item = PathBuf>,
    ) -> BTreeSet<PathBuf> {
        let is_unknown =
            |path: &PathBuf| depends::is_linted(path) && !self.files.contains_key(path);
        let (gone, there): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = seen
            .into_iter()
            .filter(is_unknown)
            .partition(|path| path.symlink_metadata().is_err());
        self.glimpsed.extend(there);
        gone
    }

    pub(super) fn old_names(&mut self) -> BTreeSet<PathBuf> {
        std::mem::take(&mut self.old_names)
    }

    pub(super) fn has_printed(&mut self, line: String) {
        self.last_lines.push_back(line);
        if self.last_lines.len() > MOST_PRINTED {
            drop(self.last_lines.pop_front());
        }
    }

    fn holds_what_was_printed(&self, file: &Path) -> bool {
        if !self.standard_output.is_empty()
            && stamp(file).is_some_and(|stamp| {
                self.standard_output
                    .iter()
                    .any(|out| out.file == stamp.file)
            })
        {
            return true;
        }
        if self.last_lines.is_empty() {
            return false;
        }
        let end = || -> std::io::Result<Vec<u8>> {
            let mut file = rasp_write::once_let_go(file, || std::fs::File::open(file))?;
            let from = file.metadata()?.len().saturating_sub(END_OF_AN_OUTPUT);
            _ = file.seek(SeekFrom::Start(from))?;
            let mut end = Vec::new();
            _ = file.take(END_OF_AN_OUTPUT).read_to_end(&mut end)?;
            Ok(end)
        };
        end().is_ok_and(|end| {
            self.last_lines
                .iter()
                .any(|line| memchr::memmem::find(&end, line.as_bytes()).is_some())
        })
    }

    pub(super) fn just_left_out(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.just_left_out)
    }

    pub(super) fn forget_content(&mut self, path: &Path) {
        if let Some(known) = self.files.get_mut(path) {
            known.is_forgotten = true;
            known.content = None;
        }
    }

    pub(super) fn knows_folder(&self, path: &Path) -> bool {
        self.folders
            .get(path)
            .is_some_and(|known| *known == folder_at(path))
    }

    pub(super) fn has_lost_folder(&self, path: &Path) -> bool {
        self.folders.contains_key(path) && !self.knows_folder(path)
    }

    fn look_at_ignored_configs(&mut self, paths: &[PathBuf], delta: &mut Delta) {
        for path in paths {
            let is_near = path
                .parent()
                .is_some_and(|folder| self.folders.contains_key(folder));
            if !is_near
                || self.files.contains_key(path)
                || self.outside.contains_key(path)
                || delta.removed.contains(path)
                || !(depends::is_config(path) || shapes_the_walk(path))
            {
                continue;
            }
            let known = self.ignored.get(path).copied();
            match look(path, known, true) {
                Look::Same => {}
                Look::Gone => {
                    if self.ignored.remove(path).is_some() || !depends::is_made_by_a_linter(path) {
                        _ = delta.removed.insert(path.clone());
                    }
                }
                Look::Now(now) => {
                    _ = self.ignored.insert(path.clone(), now);
                    match known {
                        None => _ = delta.created.insert(path.clone()),
                        Some(known) if known.holds_the_same(&now) => {
                            if known.stamp != now.stamp {
                                _ = delta.unseen.insert(path.clone());
                            }
                        }
                        Some(_) => _ = delta.changed.insert(path.clone()),
                    }
                }
            }
        }
    }

    fn look_outside(&mut self, delta: &mut Delta) {
        let mut found: BTreeSet<PathBuf> = BTreeSet::new();
        for folder in &self.above {
            found.extend(configs_in(folder).filter(|path| path.is_file()));
        }
        for path in self.outside.keys().filter(|path| !found.contains(*path)) {
            _ = delta.removed.insert(path.clone());
        }
        self.outside.retain(|path, _| found.contains(path));
        for path in found {
            let known = self.outside.get(&path).copied();
            let Look::Now(now) = look(&path, known, true) else {
                continue;
            };
            _ = self.outside.insert(path.clone(), now);
            match known {
                None => _ = delta.created.insert(path),
                Some(known) if known.content != now.content => _ = delta.changed.insert(path),
                Some(known) if known.stamp != now.stamp => _ = delta.unseen.insert(path),
                Some(_) => {}
            }
        }
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.keys()
    }

    pub(super) fn is_link_to_elsewhere(&self, path: &Path) -> bool {
        path.is_symlink()
            && path.is_file()
            && !self.is_watched(path)
            && path
                .canonicalize()
                .is_ok_and(|target| !self.is_watched(&target))
    }

    pub(super) fn is_link_to_a_watched_file(&self, name: &str) -> bool {
        let path = self.root.join(name);
        !self.is_watched(&path)
            && path.is_symlink()
            && path
                .canonicalize()
                .is_ok_and(|target| self.is_watched(&target))
    }

    pub(super) fn is_watched(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }
}

fn is_a_draft(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| DRAFTS.iter().any(|draft| extension == *draft))
}

fn leads_elsewhere(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().as_encoded_bytes();
    let is_lock_of_emacs = name.starts_with(b".#");
    path.is_symlink()
        && !is_lock_of_emacs
        && !depends::is_made_by_a_linter(path)
        && !is_a_draft(path)
}

fn has_plain_extension(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension
            .as_encoded_bytes()
            .iter()
            .all(u8::is_ascii_alphanumeric)
    })
}

fn beneath<'a, Any>(
    map: &'a BTreeMap<PathBuf, Any>,
    path: &'a Path,
) -> impl Iterator<Item = &'a PathBuf> {
    map.range(path.to_path_buf()..)
        .map(|(inner, _)| inner)
        .take_while(move |inner| inner.starts_with(path))
}

enum Look {
    Same,
    Gone,
    Now(Known),
}

fn look(path: &Path, known: Option<Known>, named: bool) -> Look {
    let now = stamp(path);
    if let Some(known) = known
        && !known.is_forgotten
        && known.stamp == now
        && (!named || now.is_some_and(|now| now.settled()))
    {
        return Look::Same;
    }
    now.map_or(Look::Gone, |now| {
        let large = now.len > crate::skipped::MAX_BYTES;
        Look::Now(Known {
            stamp: Some(now),
            content: (!large).then(|| content(path)).flatten(),
            is_from_before: false,
            is_forgotten: false,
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
            ..Delta::default()
        }
    }

    #[test]
    fn queued_changes_add_up_to_what_happened_since_the_last_run() {
        let mut queued = delta(&["a"], &["b", "c"], &["d", "e"]);
        queued.merge(delta(&["b", "f"], &["d"], &["a", "c"]));
        let mut sum = delta(&["d", "f"], &["b"], &["a", "e"]);
        sum.unseen = paths(&["c", "d"]);
        assert_eq!(queued, sum);
        assert!(queued.may_have_come_or_gone(Path::new("d")));
        assert!(!queued.may_have_come_or_gone(Path::new("f")));
    }

    fn tree_of(files: &[(&str, &str)]) -> (tempfile::TempDir, Tree) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for (name, text) in files {
            std::fs::write(root.join(name), text).unwrap();
        }
        let configs = Arc::new(config::Tree::new(&root, None).unwrap());
        let tree = Tree::open(root.clone(), vec![root], configs, |_| {}).unwrap();
        (folder, tree)
    }

    #[test]
    fn a_fresh_file_is_read_again_when_events_were_lost() {
        let (_folder, mut tree) = tree_of(&[("a.js", "let a;")]);
        let path = tree.root.join("a.js");
        tree.files.get_mut(&path).unwrap().content = Some(0);
        let delta = tree.update(&BTreeSet::new(), true).unwrap();
        assert_eq!(delta.changed, BTreeSet::from([path]));
    }

    #[test]
    fn a_run_that_misses_a_moved_file_names_its_new_place_too() {
        let (_folder, tree) = tree_of(&[("a.js", "let a;"), ("b.js", "let b;")]);
        let at = |name: &str| tree.root.join(name);
        std::fs::rename(at("b.js"), at("d.js")).unwrap();
        std::fs::write(at("c.js"), "let c;").unwrap();
        let compared = tree.compare(vec![at("a.js"), at("c.js"), at("d.js")]);
        assert_eq!(compared.unlisted, [at("b.js")]);
        assert_eq!(compared.unknown, [at("c.js"), at("d.js")]);
        assert_eq!(compared.new_names, [at("d.js")]);
        let compared = tree.compare(vec![at("a.js"), at("b.js"), at("d.js")]);
        assert!(compared.new_names.is_empty(), "{compared:?}");
    }

    #[test]
    fn a_file_that_was_saved_during_a_long_run_is_recent() {
        let (_folder, mut tree) = tree_of(&[]);
        let ago = |seconds| SystemTime::now() - Duration::from_secs(seconds);
        for (name, age, is_recent) in [("a.js", 100, true), ("b.js", 300, false)] {
            tree.looks = [ago(200); 2];
            tree.opened = Some(ago(400));
            let path = tree.root.join(name);
            std::fs::write(&path, "let a;").unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(ago(age)).unwrap();
            drop(file);
            drop(tree.update(&BTreeSet::from([path.clone()]), false).unwrap());
            assert_eq!(tree.is_recent(&path), is_recent, "{name}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_text_that_was_forgotten_is_new_and_its_file_is_still_known() {
        let (folder, mut tree) = tree_of(&[("a.js", "let a;")]);
        let path = tree.root.join("a.js");
        let told = BTreeSet::from([path.clone()]);
        let older = folder.path().with_extension("older");
        std::fs::write(&older, "let b;").unwrap();
        let ago = SystemTime::now() - Duration::from_secs(5);
        for name in [&path, &older] {
            let file = std::fs::File::options().write(true).open(name).unwrap();
            file.set_modified(ago).unwrap();
        }
        drop(tree.update(&told, false).unwrap());
        for has_moved_here in [false, true] {
            tree.forget_content(&path);
            if has_moved_here {
                std::fs::rename(&older, &path).unwrap();
            }
            let delta = tree.update(&told, false).unwrap();
            assert_eq!(delta.changed, told);
            assert_eq!(tree.is_moved(&path), has_moved_here);
        }
    }
}
