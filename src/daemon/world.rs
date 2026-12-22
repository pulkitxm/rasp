use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nix::libc::{dev_t, ino_t, off_t};
use nix::sys::stat::{FileStat, SFlag, lstat, stat};
use nix::sys::time::{TimeSpec, TimeValLike as _};
use twox_hash::XxHash3_128;

use crate::engine;

const SECOND: i64 = 1_000_000_000;
const SETTLE_NANOS: i64 = 200_000_000;
const COARSE_SETTLE_NANOS: i64 = 2 * SECOND;
const SETTLE: Duration = Duration::from_millis(220);
const MAX_ENTRIES: usize = 500_000;
const MAX_THREADS: usize = 8;
const PER_THREAD: usize = 2_000;
const PER_TURN: usize = 256;
const BUILD_ATTEMPTS: usize = 4;
const IGNORE_FILES: [&str; 3] = [".gitignore", ".ignore", ".raspignore"];
const PROBED_FILES: [&str; 2] = ["package.json", "pyvenv.cfg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: off_t,
    modified: i64,
    changed: i64,
    inode: ino_t,
    device: dev_t,
}

impl Stamp {
    fn of(meta: &FileStat) -> Self {
        Self {
            size: meta.st_size,
            modified: TimeSpec::new(meta.st_mtime, meta.st_mtime_nsec).num_nanoseconds(),
            changed: TimeSpec::new(meta.st_ctime, meta.st_ctime_nsec).num_nanoseconds(),
            inode: meta.st_ino,
            device: meta.st_dev,
        }
    }

    fn at(path: &Path) -> Option<Self> {
        Some(Self::of(&stat(path).ok()?))
    }

    const fn loose(&self, now: i64) -> bool {
        let settle = if self.changed % SECOND == 0 {
            COARSE_SETTLE_NANOS
        } else {
            SETTLE_NANOS
        };
        now.saturating_sub(self.changed) < settle
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_nanos()).ok())
        .unwrap_or(i64::MIN)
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
    touched: u64,
}

impl File {
    fn read(path: &Path, now: i64) -> Option<Self> {
        let meta = lstat(path).ok()?;
        let stamp = Stamp::of(&meta);
        regular(&meta).then_some(Self {
            path: raw(path)?,
            stamp,
            loose: stamp.loose(now),
            touched: 0,
        })
    }

    fn sweep(&mut self, now: i64, version: u64) -> bool {
        let Ok(meta) = lstat(&*self.path) else {
            return false;
        };
        let stamp = Stamp::of(&meta);
        if self.loose || stamp != self.stamp {
            if !regular(&meta) {
                return false;
            }
            self.stamp = stamp;
            self.loose = stamp.loose(now);
            self.touched = version;
        }
        true
    }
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
    fn read(path: &Path, now: i64, visit: &mut dyn FnMut(&OsStr)) -> Option<Self> {
        let at = here(path);
        let stamp = Stamp::at(at)?;
        Some(Self {
            path: raw(at)?,
            stamp,
            loose: stamp.loose(now),
            moved: 0,
            listing: listing(at, visit)?,
        })
    }

    fn path(&self) -> &Path {
        let path = plain(&self.path);
        path.strip_prefix(".").unwrap_or(path)
    }

    fn sweep(&mut self, now: i64, version: u64) -> bool {
        let Ok(meta) = stat(&*self.path) else {
            return false;
        };
        let stamp = Stamp::of(&meta);
        if self.loose || stamp != self.stamp {
            self.stamp = stamp;
            self.loose = stamp.loose(now);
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
    moved: u64,
    content: Option<u128>,
}

impl Rules {
    fn read(path: PathBuf, now: i64) -> Self {
        let stamp = Stamp::at(&path);
        Self {
            stamp,
            loose: stamp.is_some_and(|stamp| stamp.loose(now)),
            moved: 0,
            content: Self::content(&path),
            path: path.into(),
        }
    }

    fn content(path: &Path) -> Option<u128> {
        std::fs::read(path)
            .ok()
            .map(|bytes| XxHash3_128::oneshot(&bytes))
    }

    fn sweep(&mut self, now: i64, version: u64) -> bool {
        let stamp = Stamp::at(&self.path);
        if self.loose || stamp != self.stamp {
            self.stamp = stamp;
            self.loose = stamp.is_some_and(|stamp| stamp.loose(now));
            self.moved = version;
            return Self::content(&self.path) == self.content;
        }
        true
    }
}

#[derive(Debug)]
struct Tracked {
    dir: PathBuf,
    index: Rules,
    sources: bool,
}

impl Tracked {
    fn read(dir: PathBuf, now: i64) -> Self {
        let index = dir
            .ancestors()
            .skip(1)
            .find(|ancestor| ancestor.join(".git").exists())
            .and_then(engine::index_file)
            .unwrap_or_default();
        Self {
            index: Rules::read(index, now),
            sources: engine::holds_tracked_sources(&dir),
            dir,
        }
    }

    fn sweep(&mut self, now: i64, version: u64) -> bool {
        if self.index.sweep(now, version) {
            return true;
        }
        self.index.content = Rules::content(&self.index.path);
        engine::holds_tracked_sources(&self.dir) == self.sources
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
        let tree = Mutex::new(Self::default());
        let failure = Mutex::new(None);
        let fail = |reason: String| {
            if let Ok(mut failure) = failure.lock() {
                _ = failure.get_or_insert(reason);
            }
        };
        ignore::WalkBuilder::new(top)
            .hidden(false)
            .ignore(false)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(false)
            .parents(true)
            .require_git(false)
            .filter_entry(|entry| {
                entry.file_name() != ".git" || !entry.file_type().is_some_and(|t| t.is_dir())
            })
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            fail(error.to_string());
                            return ignore::WalkState::Quit;
                        }
                    };
                    let Ok(rel) = entry.path().strip_prefix(top) else {
                        fail(format!("{} is outside", entry.path().display()));
                        return ignore::WalkState::Quit;
                    };
                    let path = if rel.as_os_str().is_empty() {
                        base.to_path_buf()
                    } else {
                        base.join(rel)
                    };
                    let Some(file_type) = entry.file_type() else {
                        return ignore::WalkState::Continue;
                    };
                    let Ok(mut tree) = tree.lock() else {
                        return ignore::WalkState::Quit;
                    };
                    match kind(file_type) {
                        b'd' => tree.dirs.push(path),
                        b'f' => tree.files.push(path),
                        _ => {}
                    }
                    if tree.files.len() + tree.dirs.len() > MAX_ENTRIES {
                        drop(tree);
                        fail(format!("more than {MAX_ENTRIES} files"));
                        return ignore::WalkState::Quit;
                    }
                    ignore::WalkState::Continue
                })
            });
        if let Some(reason) = failure.into_inner().unwrap_or_default() {
            return Err(Refusal::Never(reason));
        }
        let mut tree = tree.into_inner().map_err(|_| Refusal::Moving)?;
        tree.files.sort_unstable();
        tree.dirs.sort_unstable();
        Ok(tree)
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
    links: Vec<Link>,
    rules: Vec<Rules>,
    tracked: Vec<Tracked>,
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
        let now = now();
        let Some(identity) = identity(top) else {
            return Ok(None);
        };
        let Some(Stamp { device, .. }) = Stamp::at(top) else {
            return Ok(None);
        };
        let mut rules = Vec::new();
        let mut dirs = Vec::with_capacity(tree.dirs.len());
        let mut tracked = Vec::new();
        let mut links = Vec::new();
        for path in &tree.dirs {
            let mut named = Vec::new();
            let mut git = false;
            let mut probed = Vec::new();
            let dir = Dir::read(path, now, &mut |name| {
                git |= name == ".git";
                if PROBED_FILES.iter().any(|known| name == *known) {
                    probed.push(path.join(name));
                }
                if IGNORE_FILES.iter().any(|known| name == *known) {
                    named.push(path.join(name));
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
                probed
                    .iter()
                    .filter(|path| path.is_symlink())
                    .filter_map(|path| Link::read(path)),
            );
            if git {
                named.extend(exclude_files(path)?);
            }
            rules.extend(named.into_iter().map(|path| Rules::read(path, now)));
            if path
                .file_name()
                .is_some_and(|name| name == "out" || name == "target")
            {
                tracked.push(Tracked::read(absolute(top, base, path), now));
            }
            dirs.push(dir);
        }
        for ancestor in top.ancestors().skip(1) {
            let named = IGNORE_FILES.iter().map(|name| ancestor.join(name));
            rules.extend(
                named
                    .chain(exclude_files(ancestor)?)
                    .map(|path| Rules::read(path, now)),
            );
        }
        let files: Option<Vec<File>> = tree
            .files
            .iter()
            .map(|path| File::read(path, now))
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
            links,
            rules,
            tracked,
        }))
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
        let now = now();
        self.version += 1;
        let version = self.version;
        if identity(&self.top) != Some(self.identity)
            || identity(here(&self.base)) != Some(self.identity)
        {
            return false;
        }
        let still = self.rules.iter_mut().all(|rules| rules.sweep(now, version))
            && self.links.iter().all(Link::sweep)
            && self
                .tracked
                .iter_mut()
                .all(|tracked| tracked.sweep(now, version));
        if !still {
            return false;
        }
        let threads = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(MAX_THREADS)
            .min(self.files.len().div_ceil(PER_THREAD))
            .max(1);
        let moved = AtomicBool::new(false);
        let files = Mutex::new(self.files.chunks_mut(PER_TURN));
        let dirs = Mutex::new(self.dirs.chunks_mut(PER_TURN));
        let run = || {
            while !moved.load(Ordering::Relaxed) {
                let same = if let Some(dirs) = turn(&dirs) {
                    dirs.iter_mut().all(|dir| dir.sweep(now, version))
                } else if let Some(files) = turn(&files) {
                    files.iter_mut().all(|file| file.sweep(now, version))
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
                drop(scope.spawn(run));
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
        self.dirs.iter().any(|dir| dir.moved > version)
            || self
                .rules
                .iter()
                .chain(self.tracked.iter().map(|tracked| &tracked.index))
                .any(|rules| rules.moved > version)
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
        return Ok(vec![git.join("info/exclude")]);
    }
    let text = std::fs::read_to_string(&git).unwrap_or_default();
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
            return Ok(found);
        }
        let common = std::fs::read_to_string(&link).unwrap_or_default();
        found.push(link);
        if let Some(common) = common.lines().next() {
            found.push(target.join(common).join("info/exclude"));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
