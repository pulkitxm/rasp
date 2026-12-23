mod pause;
mod room;
mod swap;
mod turns;
mod writers;

#[cfg(unix)]
#[path = "unix.rs"]
mod platform;

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use tempfile::{NamedTempFile, PathPersistError, TempPath};

use crate::platform::Seen;
use crate::room::Rooms;
use crate::swap::{CHANGED, Swap, Swapped};
use crate::turns::Turn;
pub use crate::writers::{Unsaved, Writers};

const PREFIX: &str = ".rasp-";
const SUFFIX: &str = ".tmp";
const FORGOTTEN: Duration = Duration::from_mins(10);

const TRIES: usize = 4;
const CREATED: &str =
    "the file was created while rasp was running, so it was left alone; run rasp again";
const DELETED: &str = "the file was deleted while rasp was running";

static WRITING: RwLock<()> = RwLock::new(());

fn writing() -> RwLockReadGuard<'static, ()> {
    WRITING.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn wait_and_block() -> RwLockWriteGuard<'static, ()> {
    let blocked = WRITING.write().unwrap_or_else(PoisonError::into_inner);
    room::abandon();
    blocked
}

enum Found {
    Special(File),
    Plain(Seen, Option<File>),
}

fn resolve(path: &Path) -> io::Result<Option<PathBuf>> {
    match std::fs::canonicalize(path) {
        Ok(target) => Ok(Some(target)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) if std::fs::symlink_metadata(path)?.is_symlink() => Err(error),
        Err(_) => Ok(Some(path.to_path_buf())),
    }
}

fn look(target: &Path, is_fix: bool) -> io::Result<Found> {
    if is_fix && !std::fs::symlink_metadata(target)?.is_file() {
        return Err(io::Error::other(CHANGED));
    }
    let file = platform::patient(|| OpenOptions::new().read(is_fix).write(true).open(target))?;
    let seen = Seen::of(&file)?;
    Ok(if seen.metadata().is_file() {
        Found::Plain(seen, platform::hold(file))
    } else {
        Found::Special(file)
    })
}

pub fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    put(&Rooms::default(), path, None, contents.as_ref())
}

pub fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let _writing = writing();
    let created = if resolve(path)?.is_some() {
        Err(ErrorKind::AlreadyExists.into())
    } else {
        create(path, contents.as_ref(), TempPath::persist_noclobber)
    };
    created.map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            io::Error::new(ErrorKind::AlreadyExists, CREATED)
        } else {
            error
        }
    })
}

pub fn update(path: &Path, read: impl AsRef<[u8]>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let read = Some(read.as_ref());
    put(&Rooms::default(), path, read, contents.as_ref())
}

pub fn remove(path: &Path, read: impl AsRef<[u8]>) -> io::Result<()> {
    let _writing = writing();
    let turn = Turn::take(whole(path));
    swap::take_out(turn.path(), read.as_ref(), &pause::at)
}

pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let _writing = writing();
    let (from, to) = (whole(from), whole(to));
    match platform::move_new(&from, &to) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => copy_new(&from, &to),
        moved => moved,
    }
}

fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let found = std::fs::symlink_metadata(from)?;
    if !found.is_file() {
        return Err(ErrorKind::CrossesDevices.into());
    }
    let copy = beside(parent(to), |_| {})?.into_temp_path();
    _ = std::fs::copy(from, &copy)?;
    let written = File::options().append(true).open(&copy)?;
    written.set_modified(found.modified()?)?;
    settle(&written)?;
    drop(written);
    copy.persist_noclobber(to).map_err(|error| error.error)?;
    std::fs::remove_file(from)
}

fn whole(path: &Path) -> PathBuf {
    match (std::fs::canonicalize(parent(path)), path.file_name()) {
        (Ok(folder), Some(name)) => folder.join(name),
        _ => path.to_path_buf(),
    }
}

#[must_use]
pub fn changed() -> io::Error {
    io::Error::other(CHANGED)
}

fn put(rooms: &Rooms, path: &Path, read: Option<&[u8]>, contents: &[u8]) -> io::Result<()> {
    let _writing = writing();
    for tries in 1..=TRIES {
        let Some(target) = resolve(path)? else {
            return match read {
                Some(_) => Err(deleted()),
                None => create(path, contents, TempPath::persist),
            };
        };
        let turn = Turn::take(target);
        let (before, held) = match look(turn.path(), read.is_some()) {
            Ok(Found::Plain(before, held)) => (before, held),
            Ok(Found::Special(mut file)) => return file.write_all(contents),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if tries < TRIES {
                    continue;
                }
                return Err(deleted());
            }
            Err(error) => return Err(error),
        };
        let (now, new) = match read {
            None => (None, Cow::Borrowed(contents)),
            Some(read) => match join(&turn, read, contents) {
                Ok(Some((now, new))) => (Some(now), new),
                Ok(None) => return Ok(()),
                Err(error) => return Err(error),
            },
        };
        let swap = Swap {
            target: turn.path(),
            before: &before,
            held: held.as_ref(),
            read: now.as_deref(),
            contents: &new,
            last_try: tries == TRIES,
            pause: &pause::at,
            exchange: platform::exchange,
        };
        match swap.run(rooms) {
            Ok(Swapped::Done) => {
                if let (Some(read), Some(now)) = (read, now) {
                    turn.saved(read, &now, &new);
                }
                return Ok(());
            }
            Ok(Swapped::Touched) => {}
            Ok(Swapped::Displaced(error)) => return Err(error),
            Err(error) => return already(turn.path(), contents, error),
        }
    }
    Err(io::Error::other(CHANGED))
}

type Joined<'a> = (Vec<u8>, Cow<'a, [u8]>);

fn join<'a>(turn: &Turn, read: &[u8], contents: &'a [u8]) -> io::Result<Option<Joined<'a>>> {
    let now = match platform::patient(|| std::fs::read(turn.path())) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(deleted()),
        now => now?,
    };
    if now == read {
        return Ok(Some((now, Cow::Borrowed(contents))));
    }
    if now == contents {
        return Ok(None);
    }
    match turn.join(read, &now, contents) {
        Some(joined) => joined.map(|new| Some((now, Cow::Owned(new)))),
        None => Err(io::Error::other(CHANGED)),
    }
}

fn deleted() -> io::Error {
    io::Error::new(ErrorKind::NotFound, DELETED)
}

fn already(target: &Path, contents: &[u8], error: io::Error) -> io::Result<()> {
    match std::fs::read(target) {
        Ok(now) if now == contents => Ok(()),
        _ => Err(error),
    }
}

fn create(
    path: &Path,
    contents: &[u8],
    place: fn(TempPath, PathBuf) -> Result<(), PathPersistError>,
) -> io::Result<()> {
    let mut path = path.to_path_buf();
    while let Ok(target) = std::fs::read_link(&path) {
        path = parent(&path).join(target);
    }
    path = whole(&path);
    clear(parent(&path));
    let mut staged = beside(parent(&path), |options| permit(options, 0o666))?;
    staged.write_all(contents)?;
    settle(staged.as_file())?;
    place(staged.into_temp_path(), path).map_err(|error| error.error)
}

fn settle(file: &File) -> io::Result<()> {
    match platform::sync(file) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::InvalidInput | ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        synced => synced,
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn is_staged(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|name| name.strip_suffix(SUFFIX))
        .is_some_and(|name| name.len() == 6 && name.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn clear(folder: &Path) {
    static CLEARED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let mut cleared = CLEARED.lock().unwrap_or_else(PoisonError::into_inner);
    if !cleared.insert(folder.to_path_buf()) {
        return;
    }
    drop(cleared);
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(is_staged))
        .for_each(|entry| forget(&entry.path()));
}

pub fn forget(staged: &Path) {
    let old =
        std::fs::symlink_metadata(staged).is_ok_and(|found| found.is_file() && is_old(&found));
    if old {
        drop(std::fs::remove_file(staged));
    }
}

pub fn sweep(folder: &Path) {
    room::sweep(folder);
}

fn is_old(metadata: &Metadata) -> bool {
    let age = metadata
        .modified()
        .ok()
        .and_then(|time| time.elapsed().ok());
    age.is_some_and(|age| age > FORGOTTEN)
}

fn beside(directory: &Path, prepare: impl Fn(&mut OpenOptions)) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(PREFIX)
        .suffix(SUFFIX)
        .make_in(directory, |path| {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            prepare(&mut options);
            options.open(path)
        })
}

#[cfg(unix)]
fn permit(options: &mut OpenOptions, mode: u32) {
    std::os::unix::fs::OpenOptionsExt::mode(options, mode);
}

#[cfg(not(unix))]
const fn permit(_: &mut OpenOptions, _: u32) {}
