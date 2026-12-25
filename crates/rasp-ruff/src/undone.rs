use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ruff_linter::source_kind::SourceError;
use ruff_notebook::NotebookError;

#[derive(Debug)]
pub enum Undone {
    Read(io::Error),
    Write(io::Error),
}

static UNDONE: Mutex<Vec<(PathBuf, Undone)>> = Mutex::new(Vec::new());

#[must_use]
pub fn take() -> Vec<(PathBuf, Undone)> {
    std::mem::take(&mut *UNDONE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn record(path: &Path, undone: Undone) {
    UNDONE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((path.to_path_buf(), undone));
}

pub(crate) fn is_closed(path: &Path, error: &SourceError) -> bool {
    let (SourceError::Io(error) | SourceError::Notebook(NotebookError::Io(error))) = error else {
        return false;
    };
    let closed = !matches!(
        error.kind(),
        ErrorKind::InvalidData | ErrorKind::NotFound | ErrorKind::NotADirectory
    ) && !path.is_dir();
    if closed {
        record(
            path,
            Undone::Read(io::Error::new(error.kind(), error.to_string())),
        );
    }
    closed
}

pub(crate) fn save(path: &Path, read: impl AsRef<[u8]>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    save_and(path, read, bytes, || {})
}

pub(crate) fn save_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    bytes: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    rasp_write::update_and(path, read, bytes, written).inspect_err(|error| {
        record(
            path,
            Undone::Write(io::Error::new(error.kind(), error.to_string())),
        );
    })
}
