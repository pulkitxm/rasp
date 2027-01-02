use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::free::once_let_go;
use crate::preview;
use crate::turns::Turn;
use crate::unread::although_replaced;

struct Held {
    names: Vec<PathBuf>,
    contents: Mutex<Vec<u8>>,
}

impl Held {
    fn contents(&self) -> MutexGuard<'_, Vec<u8>> {
        self.contents.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keep(&self, contents: Vec<u8>) {
        *self.contents() = contents;
    }
}

static HELD: OnceLock<Held> = OnceLock::new();

pub fn names_of(path: &Path) -> Vec<PathBuf> {
    let real = std::fs::canonicalize(path).ok();
    let beside = path
        .parent()
        .and_then(|folder| std::fs::canonicalize(folder).ok())
        .zip(path.file_name())
        .map(|(folder, name)| folder.join(name));
    std::iter::once(path.to_path_buf())
        .chain(real)
        .chain(beside)
        .collect()
}

pub fn is_named(path: &Path, names: &[PathBuf]) -> bool {
    let known = |path: &Path| names.iter().any(|name| plain(name) == plain(path));
    known(path) || std::fs::canonicalize(path).is_ok_and(|real| known(&real))
}

fn plain(path: &Path) -> &Path {
    if !cfg!(windows) {
        return path;
    }
    path.to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|rest| !rest.starts_with("UNC"))
        .map_or(path, Path::new)
}

fn find(path: &Path) -> Option<&'static Held> {
    HELD.get().filter(|held| is_named(path, &held.names))
}

pub fn hold(names: Vec<PathBuf>, contents: Vec<u8>) {
    drop(HELD.set(Held {
        names,
        contents: Mutex::new(contents),
    }));
}

pub fn is_holding() -> bool {
    HELD.get().is_some() || preview::is_previewing()
}

pub fn is_held(path: &Path) -> bool {
    find(path).is_some() || preview::text(path).is_some()
}

pub fn held(path: &Path) -> Option<Vec<u8>> {
    find(path)
        .map(|held| held.contents().clone())
        .or_else(|| preview::text(path))
}

fn from_disk<T>(path: &Path, read: impl Fn(&Path) -> io::Result<T>) -> io::Result<T> {
    crate::reads::note(path);
    crate::has_space_to_read(path)?;
    although_replaced(|| once_let_go(path, || read(path)))
}

pub fn read_disk(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    crate::reads::note(path);
    once_let_go(path, || std::fs::read(path))
}

pub fn read_disk_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    let path = path.as_ref();
    crate::reads::note(path);
    once_let_go(path, || std::fs::read_to_string(path))
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    held(path).map_or_else(|| from_disk(path, |path| std::fs::read(path)), Ok)
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    match held(path) {
        Some(contents) => String::from_utf8(contents)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        None => from_disk(path, |path| std::fs::read_to_string(path)),
    }
}

pub(crate) fn refused() -> io::Error {
    if preview::is_previewing() {
        return io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a preview creates, moves and removes no file",
        );
    }
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "only the open file may change while its text is held in memory",
    )
}

pub(crate) fn leave_disk() -> io::Result<()> {
    if is_holding() { Err(refused()) } else { Ok(()) }
}

pub(crate) fn put(
    path: &Path,
    read: Option<&[u8]>,
    contents: &[u8],
    merges: bool,
) -> io::Result<()> {
    let held = find(path).ok_or_else(refused)?;
    let turn = Turn::take(held.names.first().cloned().unwrap_or_default());
    let Some(read) = read else {
        held.keep(contents.to_vec());
        return Ok(());
    };
    let now = held.contents().clone();
    if let Some((now, new)) = crate::join(&turn, now, read, contents, merges)? {
        turn.saved(read, &now, &new);
        held.keep(new.into_owned());
    }
    Ok(())
}
