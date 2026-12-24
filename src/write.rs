use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub(crate) use rasp_write::{Writers, changed};

const MARK: &str = "\u{feff}";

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

pub(crate) fn update(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    update_and(path, read, contents, || {})
}

pub(crate) fn update_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::update_and(path, read, contents, written)
}

pub(crate) fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::create_new(path, contents)
}

pub(crate) fn text_before(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(|text| Some(text.trim_start_matches(MARK).to_owned())),
    }
}

pub(crate) fn amend(path: &Path, read: Option<&str>, contents: &str) -> io::Result<()> {
    let Some(read) = read else {
        return create_new(path, contents);
    };
    crate::child::watch_signals();
    marked(path, read)?.map_or_else(
        || rasp_write::update(path, read, contents),
        |now| {
            let contents = [MARK, contents.trim_start_matches(MARK)].concat();
            rasp_write::update(path, now, contents)
        },
    )
}

pub(crate) fn remove(path: &Path, read: &str) -> io::Result<()> {
    let now = marked(path, read)?;
    take_away(path, now.as_deref().unwrap_or(read.as_bytes()))
}

pub(crate) fn take_away(path: &Path, read: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::remove(path, read)
}

#[derive(Debug, Clone)]
pub(crate) enum Seen {
    Text(u64),
    Link(PathBuf),
    Unread,
}

impl Seen {
    pub(crate) fn at(path: &Path) -> Self {
        std::fs::read_link(path).map_or_else(
            |_| {
                let text = path.is_file().then(|| std::fs::read(path).ok()).flatten();
                text.map_or(Self::Unread, |text| Self::Text(digest(&text)))
            },
            Self::Link,
        )
    }

    pub(crate) fn remove(&self, path: &Path) -> io::Result<()> {
        match self {
            Self::Link(target) => {
                crate::child::watch_signals();
                rasp_write::remove_link(path, target)
            }
            Self::Text(seen) => {
                let text = std::fs::read(path)?;
                if digest(&text) == *seen {
                    take_away(path, text)
                } else {
                    Err(changed())
                }
            }
            Self::Unread => Err(io::Error::other("rasp could not read it")),
        }
    }
}

fn digest(text: &[u8]) -> u64 {
    twox_hash::XxHash3_64::oneshot(text)
}

pub(crate) fn name_unsaved() -> ExitCode {
    let unsaved = rasp_write::unsaved();
    for path in &unsaved {
        drop(writeln!(
            io::stderr().lock(),
            "rasp: {} could not be saved; run rasp again",
            path.display()
        ));
    }
    ExitCode::from(if unsaved.is_empty() { 0 } else { 2 })
}

pub(crate) fn name_left_texts() {
    if let Ok(folder) = std::env::current_dir() {
        rasp_write::sweep(&folder);
    }
    for path in rasp_write::left_texts() {
        drop(writeln!(
            io::stderr().lock(),
            "warning: a run of rasp that was stopped, or is still running, left a text in {}, and it may be yours; when no rasp is running, move it back or delete it",
            dunce::simplified(&path).display()
        ));
    }
}

fn marked(path: &Path, read: &str) -> io::Result<Option<Vec<u8>>> {
    let now = std::fs::read(path)?;
    let is_marked = now
        .strip_prefix(MARK.as_bytes())
        .is_some_and(|text| text == read.as_bytes());
    Ok(is_marked.then_some(now))
}

pub(crate) fn writers() -> Writers {
    crate::child::watch_signals();
    Writers::default()
}

pub(crate) fn formatted() -> Writers {
    crate::child::watch_signals();
    Writers::of_whole_texts()
}
