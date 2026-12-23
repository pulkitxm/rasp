use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

struct Held {
    names: Vec<PathBuf>,
    contents: Mutex<Vec<u8>>,
}

impl Held {
    fn contents(&self) -> MutexGuard<'_, Vec<u8>> {
        self.contents.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

static HELD: OnceLock<Held> = OnceLock::new();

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
    HELD.get()
        .filter(|held| held.names.iter().any(|name| plain(name) == plain(path)))
}

pub fn hold(names: Vec<PathBuf>, contents: Vec<u8>) {
    drop(HELD.set(Held {
        names,
        contents: Mutex::new(contents),
    }));
}

pub fn is_holding() -> bool {
    HELD.get().is_some()
}

pub fn held(path: &Path) -> Option<Vec<u8>> {
    find(path).map(|held| held.contents().clone())
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    held(path).map_or_else(|| std::fs::read(path), Ok)
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    match held(path) {
        Some(contents) => String::from_utf8(contents)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        None => std::fs::read_to_string(path),
    }
}

pub(crate) fn keep(path: &Path, contents: &[u8]) -> io::Result<()> {
    let Some(held) = find(path) else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "only the open file may change while its text is held in memory",
        ));
    };
    let mut kept = held.contents();
    kept.clear();
    kept.extend_from_slice(contents);
    drop(kept);
    Ok(())
}
