use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use twox_hash::XxHash3_64;

const EXTENSION: &str = "journal";

const OPENED: u8 = 1;
const CLOSED: u8 = 2;
const CREATED: u8 = 3;

struct Journal {
    file: File,
    path: PathBuf,
    open: BTreeSet<PathBuf>,
}

static JOURNAL: Mutex<Option<Journal>> = Mutex::new(None);

fn journal() -> MutexGuard<'static, Option<Journal>> {
    JOURNAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn folder(base: &Path) -> PathBuf {
    base.join("rasp").join("unchecked")
}

impl Journal {
    fn start() -> io::Result<Self> {
        let base = crate::tools::cache_home::dir()
            .ok_or_else(|| io::Error::other("there is no folder for rasp's journal of fixes"))?;
        let folder = folder(base);
        std::fs::create_dir_all(&folder)?;
        let staged = tempfile::Builder::new()
            .prefix("")
            .suffix(".new")
            .tempfile_in(&folder)?;
        staged.as_file().lock()?;
        let path = staged.path().with_extension(EXTENSION);
        let file = staged.persist(&path).map_err(|error| error.error)?;
        Ok(Self {
            file,
            path,
            open: BTreeSet::new(),
        })
    }

    fn append(&mut self, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
        let mut body = vec![kind];
        for part in parts {
            body.extend(length(part)?);
            body.extend_from_slice(part);
        }
        let mut record = Vec::with_capacity(body.len() + 16);
        record.extend(length(&body)?);
        record.extend(XxHash3_64::oneshot(&body).to_le_bytes());
        record.append(&mut body);
        self.file.write_all(&record)
    }
}

fn length(part: &[u8]) -> io::Result<[u8; 8]> {
    u64::try_from(part.len())
        .map(u64::to_le_bytes)
        .map_err(io::Error::other)
}

fn named(path: &Path) -> io::Result<(PathBuf, String)> {
    let path = std::path::absolute(path)?;
    let name = path.to_str().map(str::to_owned);
    let name = name.ok_or_else(|| io::Error::other("its path is not valid UTF-8"))?;
    Ok((path, name))
}

fn record(path: &Path, kind: u8, contents: &[&[u8]]) -> io::Result<()> {
    let (path, name) = named(path)?;
    let mut slot = journal();
    let mut journal = match slot.take() {
        Some(journal) => journal,
        None => Journal::start()?,
    };
    let mut parts = vec![name.as_bytes()];
    parts.extend_from_slice(contents);
    let appended = journal.append(kind, &parts);
    if appended.is_ok() {
        _ = journal.open.insert(path);
    }
    *slot = Some(journal);
    drop(slot);
    appended
}

pub(crate) fn open(path: &Path, before: &[u8], after: &[u8]) -> io::Result<()> {
    record(path, OPENED, &[before, after])
}

pub(crate) fn created(path: &Path, contents: &[u8]) -> io::Result<()> {
    record(path, CREATED, &[contents])
}

pub(crate) fn close<'p>(paths: impl IntoIterator<Item = &'p Path>) {
    let mut slot = journal();
    let Some(mut journal) = slot.take() else {
        return;
    };
    let closed: Vec<(PathBuf, String)> = paths
        .into_iter()
        .filter_map(|path| named(path).ok())
        .filter(|(path, _)| journal.open.remove(path))
        .collect();
    if journal.open.is_empty() {
        drop(std::fs::remove_file(&journal.path));
        return;
    }
    if !closed.is_empty() {
        let names: Vec<&[u8]> = closed.iter().map(|(_, name)| name.as_bytes()).collect();
        drop(journal.append(CLOSED, &names));
    }
    *slot = Some(journal);
}

enum Entry<'b> {
    Edit(&'b [u8], &'b [u8]),
    Created(&'b [u8]),
}

fn split<'b>(bytes: &mut &'b [u8], count: u64) -> Option<&'b [u8]> {
    let (part, rest) = bytes.split_at_checked(usize::try_from(count).ok()?)?;
    *bytes = rest;
    Some(part)
}

fn number(bytes: &mut &[u8]) -> Option<u64> {
    let part = split(bytes, 8)?;
    Some(u64::from_le_bytes(part.try_into().ok()?))
}

fn parts(mut body: &[u8]) -> Option<Vec<&[u8]>> {
    let mut parts = Vec::new();
    while !body.is_empty() {
        let count = number(&mut body)?;
        parts.push(split(&mut body, count)?);
    }
    Some(parts)
}

fn replay(mut bytes: &[u8]) -> BTreeMap<PathBuf, Entry<'_>> {
    let mut entries = BTreeMap::new();
    let path = |name: &[u8]| std::str::from_utf8(name).ok().map(PathBuf::from);
    while let Some(count) = number(&mut bytes) {
        let Some(sum) = number(&mut bytes) else {
            break;
        };
        let Some(body) = split(&mut bytes, count) else {
            break;
        };
        if XxHash3_64::oneshot(body) != sum {
            break;
        }
        let Some((kind, body)) = body.split_first() else {
            break;
        };
        match (*kind, parts(body).as_deref()) {
            (OPENED, Some(&[name, before, after])) => {
                if let Some(path) = path(name) {
                    _ = entries.insert(path, Entry::Edit(before, after));
                }
            }
            (CREATED, Some(&[name, contents])) => {
                if let Some(path) = path(name) {
                    _ = entries.insert(path, Entry::Created(contents));
                }
            }
            (CLOSED, Some(names)) => {
                for name in names.iter().filter_map(|name| path(name)) {
                    _ = entries.remove(&name);
                }
            }
            _ => break,
        }
    }
    entries
}

fn say(message: &std::fmt::Arguments<'_>) {
    drop(writeln!(io::stderr().lock(), "rasp: {message}"));
}

const STOPPED: &str = "an earlier run of rasp stopped before it had checked a fix in it";

fn restore(path: &Path, entry: &Entry<'_>) -> bool {
    let shown = path.display();
    let now = match std::fs::read(path) {
        Ok(now) => now,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
        Err(error) => {
            say(&format_args!("cannot read {shown}, but {STOPPED}: {error}"));
            return false;
        }
    };
    let restored = match *entry {
        Entry::Edit(before, _) if now == before => return true,
        Entry::Edit(before, after) if now == after => {
            rasp_write::update(path, after, before).map(|()| "restored")
        }
        Entry::Edit(..) => {
            say(&format_args!(
                "{shown} was changed after {STOPPED}, so rasp left it as it is; check that it still compiles"
            ));
            return true;
        }
        Entry::Created(contents) if now == contents => {
            std::fs::remove_file(path).map(|()| "removed")
        }
        Entry::Created(_) => return true,
    };
    match restored {
        Ok(done) => {
            say(&format_args!("{done} {shown}: {STOPPED}"));
            true
        }
        Err(error) => {
            say(&format_args!(
                "cannot restore {shown}, and {STOPPED}: {error}"
            ));
            false
        }
    }
}

fn recover_file(path: &Path) {
    let Ok(mut file) = OpenOptions::new().read(true).write(true).open(path) else {
        return;
    };
    if file.try_lock().is_err() {
        return;
    }
    let mut bytes = Vec::new();
    if io::copy(&mut file, &mut bytes).is_err() || !path.exists() {
        return;
    }
    let failed = replay(&bytes)
        .iter()
        .filter(|(path, entry)| !restore(path, entry))
        .count();
    if failed == 0 {
        drop(std::fs::remove_file(path));
    }
}

pub(crate) fn recover() {
    for base in crate::tools::cache_home::places() {
        let Ok(found) = std::fs::read_dir(folder(&base)) else {
            continue;
        };
        for entry in found.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|found| found == EXTENSION) {
                recover_file(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::{CLOSED, CREATED, Entry, Journal, OPENED, replay};

    fn journal() -> (tempfile::TempDir, Journal) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.journal");
        let file = std::fs::File::create(&path).unwrap();
        let open = std::collections::BTreeSet::new();
        (dir, Journal { file, path, open })
    }

    #[test]
    fn only_entries_that_stayed_open_come_back() {
        let (_dir, mut journal) = journal();
        journal.append(OPENED, &[b"/a", b"1", b"2"]).unwrap();
        journal.append(OPENED, &[b"/b", b"3", b"4"]).unwrap();
        journal.append(OPENED, &[b"/c", b"5", b"6"]).unwrap();
        journal.append(CLOSED, &[b"/a", b"/c"]).unwrap();
        journal.append(CREATED, &[b"/lock", b"7"]).unwrap();
        journal.append(OPENED, &[b"/a", b"2", b"8"]).unwrap();
        journal.file.flush().unwrap();
        let bytes = std::fs::read(&journal.path).unwrap();
        let found: Vec<(String, Vec<u8>)> = replay(&bytes)
            .into_iter()
            .map(|(path, entry)| {
                let contents = match entry {
                    Entry::Edit(before, after) => [before, after].concat(),
                    Entry::Created(contents) => contents.to_vec(),
                };
                (path.to_str().unwrap().to_owned(), contents)
            })
            .collect();
        let wanted = [("/a", "28"), ("/b", "34"), ("/lock", "7")];
        assert_eq!(
            found,
            wanted.map(|(path, contents)| (path.to_owned(), contents.as_bytes().to_vec()))
        );
    }

    #[test]
    fn a_journal_cut_at_any_byte_gives_only_whole_records() {
        let (_dir, mut journal) = journal();
        journal
            .append(OPENED, &[b"/a", b"before", b"after"])
            .unwrap();
        journal
            .append(OPENED, &[b"/b", b"before", b"after"])
            .unwrap();
        journal.append(CLOSED, &[b"/a", b"/b"]).unwrap();
        let bytes = std::fs::read(&journal.path).unwrap();
        let counts: Vec<usize> = (0..=bytes.len())
            .map(|end| replay(&bytes[..end]).len())
            .collect();
        let steps = counts.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(steps, 3);
        assert_eq!(counts[bytes.len() - 1], 2);
        assert_eq!(counts[bytes.len()], 0);
        let mut broken = bytes;
        broken[20] ^= 1;
        assert!(replay(&broken).is_empty());
    }
}
