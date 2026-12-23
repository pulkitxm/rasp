use std::io;
use std::path::Path;

pub(crate) use rasp_write::Writers;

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

pub(crate) fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::create_new(path, contents)
}

pub(crate) fn amend(path: &Path, read: Option<&str>, contents: &str) -> io::Result<()> {
    const MARK: &str = "\u{feff}";
    let Some(read) = read else {
        return create_new(path, contents);
    };
    crate::child::watch_signals();
    let now = std::fs::read(path)?;
    let is_marked = now
        .strip_prefix(MARK.as_bytes())
        .is_some_and(|text| text == read.as_bytes());
    if is_marked {
        let marked = [MARK, contents.trim_start_matches(MARK)].concat();
        rasp_write::update(path, now, marked)
    } else {
        rasp_write::update(path, read, contents)
    }
}

pub(crate) fn writers() -> Writers {
    crate::child::watch_signals();
    Writers::default()
}
