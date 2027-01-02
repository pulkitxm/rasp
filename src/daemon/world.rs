use std::collections::BTreeSet;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::Builder;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ignore::WalkState;
use nix::libc::{dev_t, ino_t, off_t};
use nix::sys::stat::{FileStat, SFlag, lstat, stat};
use nix::sys::time::TimeSpec;
use twox_hash::XxHash3_128;

use crate::cache::Quiet;
use crate::engine::{self, Pruning, Unseen};

const FINE: Duration = Duration::from_millis(200);
const COARSE: Duration = Duration::from_secs(2);
const YOUNG: Duration = Duration::from_mins(1);
const MOST_READ: u64 = 8 << 20;
const SETTLE: Duration = Duration::from_millis(220);
const MAX_ENTRIES: usize = 500_000;
const MAX_THREADS: usize = 8;
const MOST_WALKERS: usize = 12;
const PER_THREAD: usize = 2_000;
const PER_TURN: usize = 256;
const BUILD_ATTEMPTS: usize = 4;
const IGNORE_FILES: [&str; 3] = [".gitignore", ".ignore", ".raspignore"];
const PROBED_FILES: [&str; 3] = [".git", "package.json", "pyvenv.cfg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: off_t,
    modified: TimeSpec,
    changed: TimeSpec,
    inode: ino_t,
    device: dev_t,
}

impl Stamp {
    const fn of(meta: &FileStat) -> Self {
        Self {
            size: meta.st_size,
            modified: TimeSpec::new(meta.st_mtime, meta.st_mtime_nsec),
            changed: TimeSpec::new(meta.st_ctime, meta.st_ctime_nsec),
            inode: meta.st_ino,
            device: meta.st_dev,
        }
    }

    fn at(path: &Path) -> Option<Self> {
        Some(Self::of(&stat(path).ok()?))
    }

    fn loose(&self, clock: &Clock) -> bool {
        let settled = if self.changed.tv_nsec() == 0 {
            clock.coarse
        } else {
            clock.fine
        };
        self.changed > settled
    }

    fn young(&self, clock: &Clock) -> bool {
        self.changed > clock.young
    }
}

#[derive(Debug, Clone, Copy)]
struct Clock {
    fine: TimeSpec,
    coarse: TimeSpec,
    young: TimeSpec,
}

impl Clock {
    fn now() -> Self {
        Self::at(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default(),
        )
    }

    const fn at(time: Duration) -> Self {
        Self {
            fine: TimeSpec::from_duration(time.saturating_sub(FINE)),
            coarse: TimeSpec::from_duration(time.saturating_sub(COARSE)),
            young: TimeSpec::from_duration(time.saturating_sub(YOUNG)),
        }
    }
}

pub(super) fn identity(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

fn regular(meta: &FileStat) -> bool {
    SFlag::from_bits_truncate(meta.st_mode) & SFlag::S_IFMT == SFlag::S_IFREG
}

fn raw(path: &Path) -> Option<Box<CStr>> {
    Some(CString::new(path.as_os_str().as_bytes()).ok()?.into())
}

fn plain(path: &CStr) -> &Path {
    Path::new(OsStr::from_bytes(path.to_bytes()))
}

#[derive(Debug)]
struct File {
    path: Box<CStr>,
    stamp: Stamp,
    loose: bool,
    young: Option<u128>,
    touched: u64,
}

impl File {
    fn read(path: &Path, clock: &Clock) -> Option<Self> {
        let meta = lstat(path).ok()?;
        let stamp = Stamp::of(&meta);
        regular(&meta).then_some(Self {
            path: raw(path)?,
            stamp,
            loose: stamp.loose(clock),
            young: Self::young(path, &meta, &stamp, clock),
            touched: 0,
        })
    }

    fn young(path: &Path, meta: &FileStat, stamp: &Stamp, clock: &Clock) -> Option<u128> {
        if !stamp.young(clock) {
            return None;
        }
        let small = u64::try_from(meta.st_size).is_ok_and(|size| size <= MOST_READ);
        Some(small.then(|| content(path)).flatten().unwrap_or_default())
    }

    fn sweep(&mut self, clock: &Clock, version: u64) -> bool {
        let Ok(meta) = lstat(&*self.path) else {
            return false;
        };
        let stamp = Stamp::of(&meta);
        let moved = self.loose || stamp != self.stamp;
        if moved && !regular(&meta) {
            return false;
        }
        if moved || self.young.is_some() {
            let young = Self::young(plain(&self.path), &meta, &stamp, clock);
            let read = young.or_else(|| self.young.and_then(|_| content(plain(&self.path))));
            if moved || read != self.young || read == Some(0) {
                self.touched = version;
            }
            self.stamp = stamp;
            self.loose = stamp.loose(clock);
            self.young = young;
        }
        true
    }
}

fn content(path: &Path) -> Option<u128> {
    rasp_write::read_disk(path)
        .ok()
        .map(|bytes| XxHash3_128::oneshot(&bytes))
}

#[derive(Debug)]
struct Dir {
    path: Box<CStr>,
    stamp: Stamp,
    loose: bool,
    moved: u64,
    listing: u128,
}

impl Dir {
    fn read(path: &Path, clock: &Clock, visit: &mut dyn FnMut(&OsStr)) -> Option<Self> {
        let at = here(path);
        let stamp = Stamp::at(at)?;
        Some(Self {
            path: raw(at)?,
            stamp,
            loose: stamp.loose(clock),
            moved: 0,
            listing: listing(at, visit)?,
        })
    }

    fn path(&self) -> &Path {
        let path = plain(&self.path);
        path.strip_prefix(".").unwrap_or(path)
    }

    fn sweep(&mut self, clock: &Clock, version: u64) -> bool {
        let Ok(meta) = stat(&*self.path) else {
            return false;
        };
        let stamp = Stamp::of(&meta);
        if self.loose || stamp != self.stamp {
            self.stamp = stamp;
            self.loose = stamp.loose(clock);
            self.moved = version;
            return listing(plain(&self.path), &mut |_| {}) == Some(self.listing);
        }
        true
    }
}

fn here(path: &Path) -> &Path {
    if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    }
}

fn listing(dir: &Path, visit: &mut dyn FnMut(&OsStr)) -> Option<u128> {
    let mut sum = 0_u128;
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let mut hasher = XxHash3_128::new();
        hasher.write(&[kind(entry.file_type().ok()?)]);
        hasher.write(name.as_encoded_bytes());
        sum = sum.wrapping_add(hasher.finish_128());
        visit(&name);
    }
    Some(sum)
}

fn kind(file_type: std::fs::FileType) -> u8 {
    if file_type.is_dir() {
        b'd'
    } else if file_type.is_symlink() {
        b'l'
    } else if engine::is_regular_file(file_type) {
        b'f'
    } else {
        b'o'
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Link {
    path: Box<Path>,
    stamp: Stamp,
    target: Option<Stamp>,
}

impl Link {
    fn read(path: &Path) -> Option<Self> {
        let stamp = Stamp::of(&lstat(path).ok()?);
        Some(Self {
            path: path.into(),
            stamp,
            target: Stamp::at(path),
        })
    }

    fn sweep(&self) -> bool {
        Self::read(&self.path).as_ref() == Some(self)
    }
}

#[derive(Debug)]
struct Rules {
    path: Box<Path>,
    stamp: Option<Stamp>,
    loose: bool,
    young: bool,
    moved: u64,
    content: Option<u128>,
}

impl Rules {
    fn read(path: PathBuf, clock: &Clock) -> Self {
        let stamp = Stamp::at(&path);
        Self {
            stamp,
            loose: stamp.is_some_and(|stamp| stamp.loose(clock)),
            young: stamp.is_some_and(|stamp| stamp.young(clock)),
            moved: 0,
            content: content(&path),
            path: path.into(),
        }
    }

    fn sweep(&mut self, clock: &Clock, version: u64) -> bool {
        let stamp = Stamp::at(&self.path);
        let moved = self.loose || stamp != self.stamp;
        let read = moved || self.young;
        if moved {
            self.stamp = stamp;
            self.loose = stamp.is_some_and(|stamp| stamp.loose(clock));
            self.moved = version;
        }
        self.young = stamp.is_some_and(|stamp| stamp.young(clock));
        !read || content(&self.path) == self.content
    }
}

#[derive(Debug)]
pub(super) struct Behind {
    unseen: Vec<Unseen>,
    indexes: Vec<Rules>,
    files: Vec<PathBuf>,
}

impl Behind {
    pub(super) fn read(unseen: Vec<Unseen>) -> Self {
        let clock = &Clock::now();
        Self {
            indexes: engine::indexes_of(&unseen)
                .into_iter()
                .map(|path| Rules::read(path, clock))
                .collect(),
            files: engine::tracked_behind_ignores(&unseen),
            unseen,
        }
    }

    pub(super) fn files(&mut self) -> Vec<PathBuf> {
        let clock = &Clock::now();
        let mut moved = false;
        for index in &mut self.indexes {
            if !index.sweep(clock, 0) {
                index.content = content(&index.path);
                moved = true;
            }
        }
        if moved {
            self.files = engine::tracked_behind_ignores(&self.unseen);
        }
        self.files.clone()
    }
}

#[derive(Debug)]
struct Pruned {
    dir: PathBuf,
    pruning: Pruning,
}

impl Pruned {
    fn read(top: &Path, dir: PathBuf) -> Self {
        Self {
            pruning: Pruning::of(top, &dir),
            dir,
        }
    }

    fn index(&self) -> Option<PathBuf> {
        self.dir
            .ancestors()
            .skip(1)
            .find(|ancestor| ancestor.join(".git").exists())
            .and_then(engine::index_file)
    }

    fn sweep(&self, top: &Path) -> bool {
        Pruning::of(top, &self.dir) == self.pruning
    }
}

#[derive(Debug)]
pub(super) enum Refusal {
    Moving,
    Never(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Tree {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

impl Tree {
    fn walk(top: &Path, base: &Path) -> Result<Self, Refusal> {
        let mut tree = Self::walk_by(top, base, false)?;
        let own = Self::walk_by(top, base, true)?;
        for (all, own) in [(&mut tree.files, own.files), (&mut tree.dirs, own.dirs)] {
            all.extend(own);
            all.sort_unstable();
            all.dedup();
        }
        Ok(tree)
    }

    fn walk_by(top: &Path, base: &Path, own_rules: bool) -> Result<Self, Refusal> {
        let tree = Mutex::new(Self::default());
        let failure = Mutex::new(None);
        let fail = |reason: String| {
            if let Ok(mut failure) = failure.lock() {
                _ = failure.get_or_insert(reason);
            }
        };
        let mut builder = ignore::WalkBuilder::new(top);
        if own_rules {
            _ = builder.add_custom_ignore_filename(".raspignore");
        }
        _ = builder
            .hidden(false)
            .ignore(own_rules)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(false)
            .parents(true)
            .require_git(false)
            .filter_entry(|entry| {
                entry.file_name() != ".git" || !entry.file_type().is_some_and(|t| t.is_dir())
            });
        let visit = |entry: Result<ignore::DirEntry, ignore::Error>| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    fail(error.to_string());
                    return WalkState::Quit;
                }
            };
            let Ok(rel) = entry.path().strip_prefix(top) else {
                fail(format!("{} is outside", entry.path().display()));
                return WalkState::Quit;
            };
            let path = if rel.as_os_str().is_empty() {
                base.to_path_buf()
            } else {
                base.join(rel)
            };
            let Some(file_type) = entry.file_type() else {
                return WalkState::Continue;
            };
            let Ok(mut tree) = tree.lock() else {
                return WalkState::Quit;
            };
            match kind(file_type) {
                b'd' => tree.dirs.push(path),
                b'f' => tree.files.push(path),
                _ => {}
            }
            if tree.files.len() + tree.dirs.len() > MAX_ENTRIES {
                drop(tree);
                fail(format!("more than {MAX_ENTRIES} files"));
                return WalkState::Quit;
            }
            WalkState::Continue
        };
        if rasp_write::can_start(MOST_WALKERS).is_ok() {
            builder.build_parallel().run(|| Box::new(visit));
        } else {
            _ = builder
                .build()
                .find_map(|entry| matches!(visit(entry), WalkState::Quit).then_some(()));
        }
        if let Some(reason) = failure.into_inner().unwrap_or_default() {
            return Err(Refusal::Never(reason));
        }
        tree.into_inner().map_err(|_| Refusal::Moving)
    }
}

#[derive(Debug)]
pub(super) struct World {
    top: PathBuf,
    base: PathBuf,
    identity: (u64, u64),
    version: u64,
    files: Vec<File>,
    dirs: Vec<Dir>,
    apart: Vec<Dir>,
    links: Vec<Link>,
    rules: Vec<Rules>,
    indexes: Vec<Rules>,
    pruned: Vec<Pruned>,
    above: Option<Quiet>,
}

impl World {
    pub(super) fn build(top: &Path, base: &Path, version: u64) -> Result<Self, Refusal> {
        for _ in 0..BUILD_ATTEMPTS {
            let tree = Tree::walk(top, base)?;
            let Some(mut world) = Self::stamp(top, base, version, &tree)? else {
                continue;
            };
            let version = world.version;
            if Tree::walk(top, base)? == tree && world.sweep() && !world.moved_since(version) {
                return Ok(world);
            }
            std::thread::sleep(SETTLE);
        }
        Err(Refusal::Moving)
    }

    fn stamp(top: &Path, base: &Path, version: u64, tree: &Tree) -> Result<Option<Self>, Refusal> {
        let clock = &Clock::now();
        let Some(identity) = identity(top) else {
            return Ok(None);
        };
        let Some(Stamp { device, .. }) = Stamp::at(top) else {
            return Ok(None);
        };
        let mut rules = Vec::new();
        let mut dirs = Vec::with_capacity(tree.dirs.len());
        let mut pruned = Vec::new();
        let mut links = Vec::new();
        let mut apart = Vec::new();
        for path in &tree.dirs {
            let mut named = Vec::new();
            let mut git = false;
            let mut watched = Vec::new();
            let mut inside: Vec<OsString> = Vec::new();
            let dir = Dir::read(path, clock, &mut |name| {
                inside.push(name.to_owned());
                git |= name == ".git";
                if PROBED_FILES.iter().any(|known| name == *known) {
                    watched.push(path.join(name));
                }
                if IGNORE_FILES.iter().any(|known| name == *known)
                    || crate::keep::speaks_of_others(name.as_bytes())
                {
                    named.push(path.join(name));
                }
                if let Some((below, lists)) =
                    crate::keep::often_ignored_in(here(path), name.as_bytes())
                {
                    apart.extend(Dir::read(&below, clock, &mut |_| {}));
                    named.extend(lists);
                }
            });
            let Some(dir) = dir else {
                return Ok(None);
            };
            if dir.stamp.device != device {
                return Err(Refusal::Never(format!(
                    "another file system is mounted at {}",
                    path.display()
                )));
            }
            links.extend(
                watched
                    .iter()
                    .filter(|path| path.is_symlink())
                    .filter_map(|path| Link::read(path)),
            );
            if git {
                named.extend(exclude_files(path)?);
            }
            rules.extend(named.into_iter().map(|path| Rules::read(path, clock)));
            let whole = absolute(top, base, path);
            if whole != top && Pruning::depends_on_content(&whole, &inside) {
                pruned.push(Pruned::read(top, whole));
            }
            dirs.push(dir);
        }
        for ancestor in top.ancestors().skip(1) {
            let named = IGNORE_FILES
                .iter()
                .chain(&[".git/config"])
                .map(|name| ancestor.join(name));
            rules.extend(
                named
                    .chain(exclude_files(ancestor)?)
                    .map(|path| Rules::read(path, clock)),
            );
        }
        let indexes: BTreeSet<PathBuf> = pruned.iter().filter_map(Pruned::index).collect();
        let files: Option<Vec<File>> = tree
            .files
            .iter()
            .map(|path| File::read(path, clock))
            .collect();
        let Some(files) = files else {
            return Ok(None);
        };
        Ok(Some(Self {
            top: top.to_path_buf(),
            base: base.to_path_buf(),
            identity,
            version,
            files,
            dirs,
            apart,
            links,
            rules,
            indexes: indexes
                .into_iter()
                .map(|path| Rules::read(path, clock))
                .collect(),
            pruned,
            above: None,
        }))
    }

    pub(super) fn listen_above(&mut self) {
        let above: Vec<PathBuf> = self
            .rules
            .iter()
            .filter(|rules| rules.path.is_absolute() && !rules.path.starts_with(&self.top))
            .map(|rules| rules.path.to_path_buf())
            .collect();
        self.above = Some(Quiet::over(&above));
    }

    pub(super) fn was_quiet_above(&mut self) -> bool {
        self.above.as_mut().is_none_or(Quiet::held)
    }

    pub(super) const fn version(&self) -> u64 {
        self.version
    }

    pub(super) const fn len(&self) -> usize {
        self.files.len()
    }

    pub(super) fn dirs(&self) -> impl Iterator<Item = PathBuf> {
        self.dirs
            .iter()
            .map(|dir| absolute(&self.top, &self.base, dir.path()))
    }

    pub(super) fn sweep(&mut self) -> bool {
        let clock = &Clock::now();
        self.version += 1;
        let version = self.version;
        if identity(&self.top) != Some(self.identity)
            || identity(here(&self.base)) != Some(self.identity)
        {
            return false;
        }
        let still = self
            .rules
            .iter_mut()
            .all(|rules| rules.sweep(clock, version))
            && self.links.iter().all(Link::sweep)
            && self.apart.iter_mut().all(|dir| dir.sweep(clock, version));
        if !still {
            return false;
        }
        for index in &mut self.indexes {
            if !index.sweep(clock, version) {
                index.content = content(&index.path);
                engine::forget_index();
            }
        }
        let threads = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(MAX_THREADS)
            .min(self.files.len().div_ceil(PER_THREAD) + self.pruned.len())
            .max(1);
        let moved = AtomicBool::new(false);
        let files = Mutex::new(self.files.chunks_mut(PER_TURN));
        let dirs = Mutex::new(self.dirs.chunks_mut(PER_TURN));
        let pruned = Mutex::new(self.pruned.iter());
        let top = self.top.as_path();
        let run = || {
            while !moved.load(Ordering::Relaxed) {
                let same = if let Some(dirs) = turn(&dirs) {
                    dirs.iter_mut().all(|dir| dir.sweep(clock, version))
                } else if let Some(files) = turn(&files) {
                    files.iter_mut().all(|file| file.sweep(clock, version))
                } else if let Some(pruned) = turn(&pruned) {
                    pruned.sweep(top)
                } else {
                    return;
                };
                if !same {
                    moved.store(true, Ordering::Relaxed);
                }
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..threads {
                if Builder::new().spawn_scoped(scope, run).is_err() {
                    break;
                }
            }
            run();
        });
        !moved.into_inner()
    }

    pub(super) fn file(&self, path: &Path) -> Option<usize> {
        let path = self.base.join(path.strip_prefix(&self.top).ok()?);
        self.files
            .binary_search_by(|file| plain(&file.path).cmp(&path))
            .ok()
    }

    pub(super) fn has_dir(&self, path: &Path) -> bool {
        let Ok(rel) = path.strip_prefix(&self.top) else {
            return false;
        };
        let path = if rel.as_os_str().is_empty() {
            self.base.clone()
        } else {
            self.base.join(rel)
        };
        self.dirs
            .binary_search_by(|dir| dir.path().cmp(&path))
            .is_ok()
    }

    pub(super) fn touched_since(&self, version: u64) -> impl Iterator<Item = usize> {
        self.files
            .iter()
            .enumerate()
            .filter(move |(_, file)| file.touched > version)
            .map(|(index, _)| index)
    }

    pub(super) fn moved_since(&self, version: u64) -> bool {
        self.dirs
            .iter()
            .chain(&self.apart)
            .any(|dir| dir.moved > version)
            || self
                .rules
                .iter()
                .chain(&self.indexes)
                .any(|rules| rules.moved > version)
            || !self.pruned.is_empty()
                && self
                    .files
                    .iter()
                    .any(|file| file.touched > version && Pruning::may_depend_on(plain(&file.path)))
    }

    pub(super) fn path(&self, index: usize) -> Option<PathBuf> {
        self.files
            .get(index)
            .map(|file| absolute(&self.top, &self.base, plain(&file.path)))
    }
}

fn turn<T>(work: &Mutex<impl Iterator<Item = T>>) -> Option<T> {
    work.lock().ok()?.next()
}

fn absolute(top: &Path, base: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(base) {
        Ok(rel) if rel.as_os_str().is_empty() => top.to_path_buf(),
        Ok(rel) => top.join(rel),
        Err(_) => path.to_path_buf(),
    }
}

fn exclude_files(dir: &Path) -> Result<Vec<PathBuf>, Refusal> {
    let git = dir.join(".git");
    if !git.is_file() {
        let mut found = vec![git.join("info/exclude")];
        if !git.is_dir() {
            found.push(git);
        }
        return Ok(found);
    }
    let text = rasp_write::read_disk_to_string(&git).unwrap_or_default();
    let mut found = vec![git];
    if let Some(target) = text
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("gitdir: "))
    {
        let target = Path::new(target);
        let link = dir.join(target).join("commondir");
        if target.is_relative() {
            if link.exists() {
                return Err(Refusal::Never(
                    "the git worktree is linked with a relative path".to_owned(),
                ));
            }
            found.push(link);
            return Ok(found);
        }
        let common = rasp_write::read_disk_to_string(&link).unwrap_or_default();
        found.push(link);
        if let Some(common) = common.lines().next() {
            found.push(target.join(common).join("info/exclude"));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
