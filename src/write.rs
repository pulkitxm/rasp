use std::io;
use std::path::Path;

pub(crate) use rasp_write::{Writers, changed};

pub(crate) fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace(path, contents)
}

pub(crate) fn update(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::update(path, read, contents)
}

pub(crate) fn writers() -> Writers {
    crate::child::watch_signals();
    Writers::default()
}
