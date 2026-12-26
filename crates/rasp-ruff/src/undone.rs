use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ruff_linter::source_kind::SourceError;
use ruff_notebook::NotebookError;

use crate::linked::Unwritten;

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

pub(crate) fn unsaved(path: &Path, error: &io::Error) {
    record(
        path,
        Undone::Write(io::Error::new(error.kind(), error.to_string())),
    );
}

pub(crate) fn save(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl Into<Vec<u8>>,
    unwritten: &Unwritten,
) -> io::Result<()> {
    save_and(path, read, contents, unwritten, || {})
}

pub(crate) fn save_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl Into<Vec<u8>>,
    unwritten: &Unwritten,
    written: impl FnOnce(),
) -> io::Result<()> {
    crate::linked::update_and(path, read.as_ref(), contents, unwritten, written)
        .inspect_err(|error| unsaved(path, error))
}
