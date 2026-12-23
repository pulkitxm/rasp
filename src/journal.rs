use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use twox_hash::XxHash3_64;

const EXTENSION: &str = "journal";

const RECOVERING: &str = "recovering.lock";

const OPENED: u8 = 1;
const CLOSED: u8 = 2;

struct Journal {
    file: File,
    path: PathBuf,
    length: u64,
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
            length: 0,
            open: BTreeSet::new(),
        })
    }

    fn append(&mut self, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
        let mut body = vec![kind];
        for part in parts {
            body.extend(number_of(part)?);
            body.extend_from_slice(part);
        }
        let mut record = Vec::with_capacity(body.len() + 16);
        record.extend(number_of(&body)?);
        record.extend(XxHash3_64::oneshot(&body).to_le_bytes());
        record.append(&mut body);
        let length = self.length;
        let written = self.seek_to(length).and_then(|()| {
            self.file.write_all(&record)?;
            self.file.sync_data()
        });
        match written {
            Ok(()) => {
                self.length += u64::try_from(record.len()).map_err(io::Error::other)?;
                Ok(())
            }
            Err(error) => {
                drop(self.file.set_len(length));
                Err(error)
            }
        }
    }

    fn seek_to(&mut self, length: u64) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(length)).map(drop)
    }
}

fn number_of(part: &[u8]) -> io::Result<[u8; 8]> {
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

pub(crate) fn open(path: &Path, before: &[u8], after: &[u8]) -> io::Result<()> {
    let (path, name) = named(path)?;
    let mut slot = journal();
    let mut journal = match slot.take() {
        Some(journal) => journal,
        None => Journal::start()?,
    };
    let appended = journal.append(OPENED, &[name.as_bytes(), before, after]);
    if appended.is_ok() {
        _ = journal.open.insert(path);
    }
    if journal.open.is_empty() {
        drop(std::fs::remove_file(&journal.path));
    } else {
        *slot = Some(journal);
    }
    drop(slot);
    appended
}

pub(crate) fn close<'p>(paths: impl IntoIterator<Item = &'p Path>) {
    let mut slot = journal();
    let Some(mut journal) = slot.take() else {
        return;
    };
    let closed: Vec<String> = paths
        .into_iter()
        .filter_map(|path| named(path).ok())
        .filter(|(path, _)| journal.open.remove(path))
        .map(|(_, name)| name)
        .collect();
    if journal.open.is_empty() {
        drop(journal.file.set_len(0));
        drop(std::fs::remove_file(&journal.path));
        return;
    }
    if !closed.is_empty() {
        let names: Vec<&[u8]> = closed.iter().map(String::as_bytes).collect();
        drop(journal.append(CLOSED, &names));
    }
    *slot = Some(journal);
}

struct Entry<'b> {
    before: &'b [u8],
    after: &'b [u8],
}

struct Replayed<'b> {
    open: BTreeMap<PathBuf, Entry<'b>>,
    whole: usize,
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

fn replay(all: &[u8]) -> Replayed<'_> {
    let mut bytes = all;
    let mut open = BTreeMap::new();
    let mut whole = 0;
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
                    _ = open.insert(path, Entry { before, after });
                }
            }
            (CLOSED, Some(names)) => {
                for name in names.iter().filter_map(|name| path(name)) {
                    _ = open.remove(&name);
                }
            }
            _ => break,
        }
        whole = all.len() - bytes.len();
    }
    Replayed { open, whole }
}

fn say(message: &std::fmt::Arguments<'_>) {
    drop(writeln!(io::stderr().lock(), "rasp: {message}"));
}

const STOPPED: &str = "an earlier run of rasp stopped before it had checked a fix in it";

fn restore(path: &Path, entry: &Entry<'_>) -> bool {
    let shown = path.display();
    let now = match std::fs::read(path) {
        Ok(now) => now,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            say(&format_args!(
                "{shown} is gone, and {STOPPED}; if you moved it, check that it still compiles"
            ));
            return true;
        }
        Err(error) => {
            say(&format_args!("cannot read {shown}, and {STOPPED}: {error}"));
            return false;
        }
    };
    if now == entry.before {
        return true;
    }
    if now != entry.after {
        say(&format_args!(
            "{shown} was changed after {STOPPED}, so rasp left it as it is; check that it still compiles"
        ));
        return true;
    }
    match rasp_write::update(path, entry.after, entry.before) {
        Ok(()) => {
            say(&format_args!("restored {shown}: {STOPPED}"));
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

fn absolute(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn recover_file(path: &Path) {
    let opened = OpenOptions::new().read(true).write(true).open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            let shown = path.display();
            say(&format_args!("cannot open the journal {shown}: {error}"));
            return;
        }
    };
    if file.try_lock().is_err() {
        return;
    }
    let mut bytes = Vec::new();
    if io::copy(&mut file, &mut bytes).is_err() || !path.exists() {
        return;
    }
    let replayed = replay(&bytes);
    let known = UNRESTORED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let (done, failed): (Vec<_>, Vec<_>) = replayed
        .open
        .iter()
        .partition(|(path, entry)| !known.contains(&absolute(path)) && restore(path, entry));
    if failed.is_empty() {
        drop(file.set_len(0));
        drop(std::fs::remove_file(path));
        return;
    }
    let left = failed.iter().map(|(path, _)| absolute(path));
    UNRESTORED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(left);
    let names: Vec<&[u8]> = done
        .iter()
        .filter_map(|(path, _)| Some(path.to_str()?.as_bytes()))
        .collect();
    let Ok(length) = u64::try_from(replayed.whole) else {
        return;
    };
    if !names.is_empty() {
        drop(file.set_len(length));
        let mut journal = Journal {
            file,
            path: path.to_path_buf(),
            length,
            open: BTreeSet::new(),
        };
        drop(journal.append(CLOSED, &names));
    }
}

fn recover_folder(folder: &Path) {
    let Ok(found) = std::fs::read_dir(folder) else {
        return;
    };
    let journals: Vec<PathBuf> = found
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|found| found == EXTENSION))
        .collect();
    if journals.is_empty() {
        return;
    }
    let alone = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(RECOVERING));
    let _alone = alone.ok().filter(|file| file.lock().is_ok());
    for path in journals {
        recover_file(&path);
    }
}

static UNRESTORED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

pub(crate) fn unrestored(files: &[PathBuf]) -> Vec<&PathBuf> {
    let unrestored = UNRESTORED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if unrestored.is_empty() {
        return Vec::new();
    }
    files
        .iter()
        .filter(|file| dunce::canonicalize(file).is_ok_and(|file| unrestored.contains(&file)))
        .collect()
}

pub(crate) fn recover() {
    for base in crate::tools::cache_home::places() {
        recover_folder(&folder(&base));
    }
}

#[cfg(test)]
mod tests {
    use super::{CLOSED, Journal, OPENED, replay};

    fn journal() -> (tempfile::TempDir, Journal) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.journal");
        let file = std::fs::File::create(&path).unwrap();
        let journal = Journal {
            file,
            path,
            length: 0,
            open: std::collections::BTreeSet::new(),
        };
        (dir, journal)
    }

    fn open_in(bytes: &[u8]) -> Vec<(String, String)> {
        replay(bytes)
            .open
            .into_iter()
            .map(|(path, entry)| {
                let contents = [entry.before, entry.after].concat();
                let contents = String::from_utf8(contents).unwrap();
                (path.to_str().unwrap().to_owned(), contents)
            })
            .collect()
    }

    #[test]
    fn only_entries_that_stayed_open_come_back() {
        let (_dir, mut journal) = journal();
        journal.append(OPENED, &[b"/a", b"1", b"2"]).unwrap();
        journal.append(OPENED, &[b"/b", b"3", b"4"]).unwrap();
        journal.append(OPENED, &[b"/c", b"5", b"6"]).unwrap();
        journal.append(CLOSED, &[b"/a", b"/c"]).unwrap();
        journal.append(OPENED, &[b"/a", b"2", b"8"]).unwrap();
        let bytes = std::fs::read(&journal.path).unwrap();
        let wanted = [("/a", "28"), ("/b", "34")];
        assert_eq!(
            open_in(&bytes),
            wanted.map(|(path, contents)| (path.to_owned(), contents.to_owned()))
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
            .map(|end| replay(&bytes[..end]).open.len())
            .collect();
        let steps = counts.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(steps, 3);
        assert_eq!(counts[bytes.len() - 1], 2);
        assert_eq!(counts[bytes.len()], 0);
        assert_eq!(replay(&bytes).whole, bytes.len());
        let mut broken = bytes;
        broken[20] ^= 1;
        assert!(replay(&broken).open.is_empty());
    }

    #[test]
    fn a_record_that_was_cut_short_does_not_hide_the_ones_after_it() {
        let (_dir, mut journal) = journal();
        journal.append(OPENED, &[b"/a", b"1", b"2"]).unwrap();
        std::io::Write::write_all(&mut journal.file, b"half a rec").unwrap();
        journal.append(OPENED, &[b"/b", b"3", b"4"]).unwrap();
        let bytes = std::fs::read(&journal.path).unwrap();
        assert_eq!(open_in(&bytes).len(), 2);
    }
}
