use std::io;
use std::path::Path;

pub(crate) fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace(path, contents)
}

pub(crate) fn replace_unchanged(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_unchanged(path, read, contents)
}

pub(crate) fn put_back(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::put_back(path, read, contents)
}
