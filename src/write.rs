use std::io;
use std::path::Path;

pub(crate) fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    replace_and(path, contents, || {})
}

pub(crate) fn replace_and(
    path: &Path,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_and(path, contents, written)
}
