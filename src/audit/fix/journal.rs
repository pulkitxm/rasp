use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
use super::outcome::fixes;
use super::plan::Files;
use crate::audit::discover::relative;
#[cfg(unix)]
use crate::audit::run::progress;
use crate::audit::store::digest;
use crate::hooks::git;
use crate::style::plural;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Entry {
    before: String,
    written: BTreeSet<String>,
    #[serde(default)]
    back: bool,
}

impl Entry {
    fn wrote(&self, found: &[u8]) -> bool {
        std::str::from_utf8(found).is_ok_and(|found| self.written.contains(&digest(&[found])))
    }
}

type Entries = BTreeMap<String, Entry>;

#[derive(Debug, Clone)]
struct Record {
    root: PathBuf,
    below: String,
    file: PathBuf,
}

#[derive(Debug)]
pub(crate) struct Journal {
    record: Record,
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "it holds the lock until it is dropped")
    )]
    lock: File,
}

type Write<'a> = &'a dyn Fn(&Path, &str) -> std::io::Result<()>;

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    crate::write::replace(path, text)
}

const PATIENCE: Duration = Duration::from_secs(5);

fn place(root: &Path) -> (PathBuf, String) {
    let inside = git::git_path(root, "rasp").and_then(|inside| {
        let below = git::text(root, &["rev-parse", "--show-prefix"])?;
        Ok((inside, below))
    });
    inside.map_or_else(
        |_| (root.join(".rasp").join("fix"), String::new()),
        |(inside, below)| (inside.join("fix"), below),
    )
}

pub(crate) fn unfinished(root: &Path) -> bool {
    let (dir, below) = place(root);
    let record = Record {
        root: root.to_path_buf(),
        below,
        file: dir.join("fix.journal"),
    };
    record.entries().map_or(true, |entries| {
        entries.iter().any(|(name, entry)| {
            !entry.back
                || std::fs::read(record.path_of(name).1).is_ok_and(|found| entry.wrote(&found))
        })
    })
}

impl Journal {
    pub(crate) fn open(root: &Path) -> Result<Self> {
        let (dir, below) = place(root);
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("cannot create {}", dir.display()))?;
        let ignore = dir.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n")
                .with_context(|| format!("cannot write {}", ignore.display()))?;
        }
        let path = dir.join("fix.lock");
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("cannot open {}", path.display()))?;
        let asked = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if asked.elapsed() < PATIENCE => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(TryLockError::WouldBlock) => {
                    bail!(
                        "another rasp audit web --fix is running in {}, or something that a build started still runs",
                        root.display()
                    )
                }
                Err(TryLockError::Error(error)) => {
                    return Err(error).with_context(|| format!("cannot lock {}", path.display()));
                }
            }
        }
        let record = Record {
            root: root.to_path_buf(),
            below,
            file: dir.join("fix.journal"),
        };
        Ok(Self { record, lock })
    }

    #[cfg(unix)]
    pub(crate) fn held(&self) -> Stdio {
        self.lock
            .try_clone()
            .map_or_else(|_| Stdio::null(), Stdio::from)
    }

    #[cfg(not(unix))]
    pub(crate) fn held(&self) -> Stdio {
        Stdio::null()
    }

    pub(crate) fn recover(&self) -> Result<Vec<String>> {
        self.record.put_back(&write, false)
    }

    #[cfg(unix)]
    pub(crate) fn guard(&self) {
        let record = self.record.clone();
        crate::child::before_stop(Box::new(move |blocked| {
            let write =
                |path: &Path, text: &str| rasp_write::replace_while_blocked(blocked, path, text);
            match record.put_back(&write, true) {
                Ok(notes) => {
                    let notes = notes.iter().map(|note| format!("rasp: {note}"));
                    tell(notes.collect::<Vec<_>>().join("\n"));
                }
                Err(error) => tell(format!("rasp: {error:#}")),
            }
        }));
    }

    #[cfg(not(unix))]
    pub(crate) const fn guard(&self) {}

    pub(crate) fn failed(&self) -> BTreeSet<String> {
        std::fs::read(self.record.failed())
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub(crate) fn remember(&self, failed: &BTreeSet<String>) {
        if failed == &self.failed() {
            return;
        }
        if let Ok(text) = serde_json::to_string(failed) {
            drop(write(&self.record.failed(), &text));
        }
    }

    #[cfg(unix)]
    pub(crate) fn clear(&self, checked: usize) {
        let then: Option<crate::child::Undo> = (checked > 0).then(|| {
            let text = format!(
                "rasp: stopped after {} checked, so they stay; git diff shows them",
                plural_were(checked)
            );
            let undo: crate::child::Undo = Box::new(move |_| tell(text));
            undo
        });
        crate::child::finish(|| self.record.clear(), then);
    }

    #[cfg(not(unix))]
    pub(crate) fn clear(&self, _checked: usize) {
        self.record.clear();
    }

    pub(crate) fn note(&self, originals: &Files, next: &Files) -> Result<()> {
        self.record.note(originals, next)
    }
}

#[cfg(unix)]
impl Drop for Journal {
    fn drop(&mut self) {
        crate::child::finish(|| {}, None);
    }
}

#[cfg(unix)]
fn plural_were(checked: usize) -> String {
    let were = if checked == 1 { "was" } else { "were" };
    format!("{} {were}", fixes(checked))
}

impl Record {
    fn failed(&self) -> PathBuf {
        self.file.with_file_name("undone.json")
    }

    fn path_of(&self, name: &str) -> (String, PathBuf) {
        name.strip_prefix(&self.below).map_or_else(
            || {
                let up = "../".repeat(self.below.matches('/').count());
                (
                    format!("{up}{name}"),
                    below(&self.root, &format!("{up}{name}")),
                )
            },
            |own| (own.to_owned(), below(&self.root, own)),
        )
    }

    fn entries(&self) -> Result<Entries> {
        let broken = || {
            format!(
                "{} is broken, and it names files that an earlier --fix left unfinished; look at them with git diff and delete it",
                self.file.display()
            )
        };
        match std::fs::read(&self.file) {
            Ok(text) => serde_json::from_slice(&text).with_context(broken),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Entries::new()),
            Err(error) => Err(error).with_context(broken),
        }
    }

    fn is_committed(&self, own: &str) -> bool {
        git::succeeds(&self.root, &["cat-file", "-e", &format!("HEAD:./{own}")])
            && git::succeeds(&self.root, &["diff", "--quiet", "HEAD", "--", own])
    }

    fn put_back(&self, write: Write<'_>, stopping: bool) -> Result<Vec<String>> {
        let mut back = Vec::new();
        let mut notes = Vec::new();
        let mut stuck = Entries::new();
        let mut why = Vec::new();
        let mut folders: BTreeSet<PathBuf> = BTreeSet::new();
        let entries = self.entries()?;
        if stopping {
            let back = entries.iter().map(|(name, entry)| {
                let entry = Entry {
                    back: true,
                    ..entry.clone()
                };
                (name.clone(), entry)
            });
            self.save(&back.collect(), write)?;
        }
        for (name, entry) in entries {
            let inside = Path::new(&name)
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
            if !inside || entry.written.is_empty() {
                continue;
            }
            let (shown, path) = self.path_of(&name);
            folders.extend(path.parent().map(Path::to_path_buf));
            let put_back = match std::fs::read(&path) {
                Ok(found) if found == entry.before.as_bytes() => continue,
                Ok(found) => {
                    if !entry.wrote(&found) {
                        if entry.back {
                            continue;
                        }
                        notes.push(format!(
                            "{shown} may hold a fix of an earlier run that was stopped, and it changed since; look at it with git diff"
                        ));
                        continue;
                    }
                    if !stopping && self.is_committed(&shown) {
                        notes.push(format!(
                            "{shown} holds a fix of an earlier run that was stopped before it was checked, and it was committed since, so rasp left it"
                        ));
                        continue;
                    }
                    write(&path, &entry.before)
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    if entry.back {
                        continue;
                    }
                    notes.push(format!(
                        "{shown} held a fix of an earlier run that was stopped, and the file is gone now"
                    ));
                    continue;
                }
                Err(error) => Err(error),
            };
            match put_back {
                Ok(()) => back.push(shown),
                Err(error) => {
                    why.push(format!("{shown}: {error}"));
                    drop(stuck.insert(name, entry));
                }
            }
        }
        for folder in folders {
            drop_unfinished(&folder);
        }
        if !stuck.is_empty() {
            self.save(&stuck, write)?;
            bail!(
                "an earlier --fix was stopped, and rasp cannot put back what it changed in {}",
                why.join(", ")
            );
        }
        if !back.is_empty() {
            notes.push(format!(
                "{}, so rasp put {} back{}: {}",
                if stopping {
                    "stopped before the fixes were checked"
                } else {
                    "an earlier --fix was stopped before it checked its fixes"
                },
                plural(back.len(), "file"),
                if stopping { "" } else { " and started again" },
                named(&back)
            ));
        }
        if !stopping {
            self.clear();
        }
        Ok(notes)
    }

    fn save(&self, entries: &Entries, write: Write<'_>) -> Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot create {}", folder.display()))?;
        }
        write(&self.file, &serde_json::to_string(entries)?)
            .with_context(|| format!("cannot write {}", self.file.display()))
    }

    fn note(&self, originals: &Files, next: &Files) -> Result<()> {
        let mut entries = self.entries()?;
        for (path, text) in next {
            let Some(before) = originals.get(path) else {
                continue;
            };
            let entry = entries
                .entry(format!("{}{}", self.below, relative(path, &self.root)))
                .or_insert_with(|| Entry {
                    before: before.clone(),
                    written: BTreeSet::new(),
                    back: false,
                });
            if text != before {
                _ = entry.written.insert(digest(&[text]));
            }
        }
        self.save(&entries, &write)
    }

    fn clear(&self) {
        drop(std::fs::remove_file(&self.file));
    }
}

fn named(files: &[String]) -> String {
    const SHOWN: usize = 5;
    let more = files.len().saturating_sub(SHOWN);
    let shown = files
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if more == 0 {
        shown
    } else {
        format!("{shown} and {more} more")
    }
}

#[cfg(unix)]
fn tell(text: String) {
    if text.is_empty() {
        return;
    }
    let (told, wait) = std::sync::mpsc::channel();
    drop(std::thread::spawn(move || {
        progress(&text);
        _ = told.send(());
    }));
    _ = wait.recv_timeout(Duration::from_secs(1));
}

fn drop_unfinished(folder: &Path) {
    const RANDOM: usize = 6;
    let ours = |name: &str| {
        name.strip_prefix(".rasp-")
            .and_then(|name| name.strip_suffix(".tmp"))
            .is_some_and(|name| {
                name.len() == RANDOM && name.chars().all(|c| c.is_ascii_alphanumeric())
            })
    };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(ours)
            && entry
                .file_type()
                .is_ok_and(|kind| !kind.is_dir() && !kind.is_symlink())
        {
            drop(std::fs::remove_file(entry.path()));
        }
    }
}

pub(crate) fn below(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |folder, part| folder.join(part))
}

#[cfg(test)]
mod tests {
    use super::{Journal, below, unfinished};
    use crate::audit::fix::plan::Files;

    #[test]
    fn a_stopped_run_is_put_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let path = below(root, "src/a.html");
        let other = root.join("b.html");
        let files = |a: &str, b: &str| {
            Files::from([(path.clone(), a.to_owned()), (other.clone(), b.to_owned())])
        };
        let journal = Journal::open(root).unwrap();
        journal
            .note(&files("one", "one"), &files("two", "two"))
            .unwrap();
        journal
            .note(&files("one", "one"), &files("three", "two"))
            .unwrap();
        assert!(unfinished(root));
        std::fs::write(&path, "two").unwrap();
        std::fs::write(&other, "someone else").unwrap();
        let half = below(root, "src/.rasp-aB3dE6.tmp");
        let own = below(root, "src/.rasp-notes.tmp");
        std::fs::write(&half, "tw").unwrap();
        std::fs::write(&own, "mine").unwrap();
        assert!(Journal::open(root).is_err(), "one run at a time");
        let notes = journal.recover().unwrap();
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "someone else");
        assert!(!half.exists(), "a half written file goes");
        assert!(own.exists(), "a file of someone else stays");
        assert!(!unfinished(root), "done");
        assert_eq!(journal.recover().unwrap().len(), 0, "nothing to say");
    }

    #[test]
    fn a_file_that_is_gone_is_named_and_one_that_cannot_be_put_back_stays_in_the_journal() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let gone = below(root, "src/a.html");
        let blocked = root.join("b.html");
        std::fs::create_dir_all(&blocked).unwrap();
        let files = |text: &str| {
            Files::from([
                (gone.clone(), text.to_owned()),
                (blocked.clone(), text.to_owned()),
            ])
        };
        let journal = Journal::open(root).unwrap();
        journal.note(&files("one"), &files("two")).unwrap();
        let said = format!("{:#}", journal.recover().unwrap_err());
        assert!(said.contains("b.html"), "{said}");
        assert!(unfinished(root), "still to do");
        std::fs::remove_dir(&blocked).unwrap();
        std::fs::write(&blocked, "two").unwrap();
        journal.note(&files("one"), &files("two")).unwrap();
        let notes = journal.recover().unwrap();
        assert!(notes.iter().any(|note| note.contains("src/a.html held")));
        assert!(notes.iter().any(|note| note.contains("again: b.html")));
        assert!(!gone.exists(), "someone took it away since");
        assert_eq!(std::fs::read_to_string(&blocked).unwrap(), "one");
        assert!(!unfinished(root), "done");
        std::fs::write(&journal.record.file, b"\xff\xfe").unwrap();
        assert!(journal.recover().is_err(), "a journal that cannot be read");
        assert!(unfinished(root), "and it stays");
    }

    #[test]
    fn a_journal_never_reaches_outside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let outside = dir.path().join("a.html");
        std::fs::write(&outside, "two").unwrap();
        let journal = Journal::open(&root).unwrap();
        let written = crate::audit::store::digest(&["two"]);
        std::fs::write(
            &journal.record.file,
            format!(r#"{{"../a.html":{{"before":"one","written":["{written}"]}}}}"#),
        )
        .unwrap();
        assert_eq!(journal.recover().unwrap().len(), 0, "nothing to say");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "two");
    }
}
