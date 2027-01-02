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
use super::pictures::Swap;
use super::plan::Files;
use crate::audit::discover::relative;
use crate::audit::run::progress;
use crate::audit::store::digest;
use crate::hooks::git;
use crate::style::plural;
use crate::write::replace_without_gap;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Entry {
    before: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<u32>,
    written: BTreeSet<String>,
}

impl Entry {
    fn wrote(&self, found: &[u8]) -> bool {
        std::str::from_utf8(found).is_ok_and(|found| self.written.contains(&digest(&[found])))
    }
}

type Entries = BTreeMap<String, Entry>;

#[derive(Debug, Serialize, Deserialize)]
struct Swapped {
    old: String,
    new: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<u32>,
    texts: Vec<String>,
}

impl Swapped {
    fn is_inside(&self) -> bool {
        [&self.old, &self.new].iter().all(|name| is_inside(name))
    }
}

fn is_inside(name: &str) -> bool {
    Path::new(name)
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
}

pub(crate) fn is_committed(root: &Path, own: &str) -> bool {
    git::succeeds(root, &["cat-file", "-e", &format!("HEAD:./{own}")])
        && git::succeeds(root, &["diff", "--quiet", "HEAD", "--", own])
}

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

type PutBack<'a> = &'a dyn Fn(&Path, Option<&[u8]>, &[u8]) -> std::io::Result<()>;

pub(crate) fn put_back(path: &Path, read: Option<&[u8]>, text: &[u8]) -> std::io::Result<()> {
    read.map_or_else(
        || crate::write::create_new(path, text),
        |read| crate::write::update(path, read, text),
    )
}

#[cfg(unix)]
pub(crate) fn mode_of(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt as _;
    let found = std::fs::metadata(path).ok()?;
    Some(found.permissions().mode())
}

#[cfg(not(unix))]
pub(crate) const fn mode_of(_: &Path) -> Option<u32> {
    None
}

#[cfg(unix)]
fn give_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "it can fail on Unix")]
const fn give_mode(_: &Path, _: u32) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_private(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    if let Some(above) = folder.parent() {
        std::fs::create_dir_all(above)?;
    }
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(_) if folder.is_dir() => Ok(()),
        made => made,
    }
}

#[cfg(not(unix))]
fn make_private(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)
}

pub(crate) fn create(
    path: &Path,
    text: &[u8],
    mode: Option<u32>,
    put_back: PutBack<'_>,
) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    put_back(path, None, text)?;
    mode.map_or(Ok(()), |mode| give_mode(path, mode))
}

pub(crate) fn read_file(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::metadata(path) {
        Ok(found) if found.is_file() => rasp_write::read_disk(path).map(Some),
        Err(error) if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Err(error)
        }
        _ => Ok(None),
    }
}

const PATIENCE: Duration = Duration::from_secs(5);

fn beside(root: &Path) -> PathBuf {
    root.join(".rasp").join("fix")
}

fn place(root: &Path) -> (PathBuf, String) {
    let inside = git::git_path(root, "rasp").and_then(|inside| {
        let below = git::text(root, &["rev-parse", "--show-prefix"])?;
        Ok((inside, below))
    });
    inside.map_or_else(
        |_| (beside(root), String::new()),
        |(inside, below)| (inside.join("fix"), below),
    )
}

pub(crate) fn unfinished(root: &Path) -> bool {
    let record = Record::of(root);
    let earlier = record.earlier();
    [Some(record), earlier].into_iter().flatten().any(|record| {
        record.entries().map_or(true, |entries| !entries.is_empty())
            || record.swapped().map_or(true, |swapped| !swapped.is_empty())
    })
}

fn lock(dir: &Path, root: &Path) -> Result<File> {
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
            Ok(()) => return Ok(lock),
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
}

impl Journal {
    pub(crate) fn open(root: &Path) -> Result<Self> {
        let record = Record::of(root);
        let dir = record.folder();
        make_private(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let ignore = dir.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n")
                .with_context(|| format!("cannot write {}", ignore.display()))?;
        }
        let held = lock(dir, root)?;
        if let Some(earlier) = record.earlier() {
            let _held = lock(earlier.folder(), root)?;
            record.take_over(&earlier)?;
        }
        Ok(Self { record, lock: held })
    }

    #[cfg(unix)]
    pub(crate) fn held(&self) -> Stdio {
        self.lock
            .try_clone()
            .map_or_else(|_| Stdio::null(), Stdio::from)
    }

    #[cfg(not(unix))]
    #[expect(clippy::unused_self, reason = "it is needed on Unix")]
    pub(crate) fn held(&self) -> Stdio {
        Stdio::null()
    }

    pub(crate) fn recover(&self) -> Result<Vec<String>> {
        self.record.put_back(&put_back, false)
    }

    #[cfg(unix)]
    pub(crate) fn guard(&self) {
        let record = self.record.clone();
        crate::child::before_stop(Box::new(move |blocked| {
            let put_back = |path: &Path, read: Option<&[u8]>, text: &[u8]| {
                rasp_write::put_while_blocked(blocked, path, read, text)
            };
            match record.put_back(&put_back, true) {
                Ok(notes) => {
                    let notes = notes.iter().map(|note| format!("rasp: {note}"));
                    tell(&notes.collect::<Vec<_>>().join("\n"));
                }
                Err(error) => tell(&format!("rasp: {error:#}")),
            }
        }));
    }

    #[cfg(not(unix))]
    #[expect(clippy::unused_self, reason = "it is needed on Unix")]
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
            drop(replace_without_gap(&self.record.failed(), text));
        }
    }

    #[cfg(unix)]
    pub(crate) fn clear(&self, checked: usize) {
        let then: Option<crate::child::Undo> = (checked > 0).then(|| {
            let text = format!(
                "rasp: stopped after {} checked, so they stay; git diff shows them",
                plural_were(checked)
            );
            let undo: crate::child::Undo = Box::new(move |_| tell(&text));
            undo
        });
        let mut left = Ok(());
        crate::child::finish(|| left = self.record.clear_all(), then);
        warn(left);
    }

    #[cfg(not(unix))]
    pub(crate) fn clear(&self, _checked: usize) {
        warn(self.record.clear_all());
    }

    pub(crate) fn keep(&self, path: &Path, before: &str) -> std::io::Result<String> {
        let name = self.record.name_of(path);
        self.record.keep(&name, before)
    }

    pub(crate) fn note(&self, originals: &Files, next: &Files) -> Result<()> {
        self.record.note(originals, next)
    }

    pub(crate) fn note_pictures(&self, swaps: &[&Swap]) -> Result<()> {
        self.record.note_pictures(swaps)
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
    fn of(root: &Path) -> Self {
        let (dir, below) = place(root);
        Self {
            root: root.to_path_buf(),
            below,
            file: dir.join("fix.journal"),
        }
    }

    fn folder(&self) -> &Path {
        self.file.parent().unwrap_or(&self.root)
    }

    fn earlier(&self) -> Option<Self> {
        let file = beside(&self.root).join("fix.journal");
        (file != self.file && file.exists()).then(|| Self {
            root: self.root.clone(),
            below: String::new(),
            file,
        })
    }

    fn take_over(&self, earlier: &Self) -> Result<()> {
        let mut entries = self.entries()?;
        for (name, entry) in earlier.entries()? {
            _ = entries
                .entry(format!("{}{name}", self.below))
                .or_insert(entry);
        }
        self.save(&entries)?;
        earlier.clear()
    }

    fn name_of(&self, path: &Path) -> String {
        format!("{}{}", self.below, relative(path, &self.root))
    }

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
            Ok(text) if text.is_empty() => Ok(Entries::new()),
            Ok(text) => serde_json::from_slice(&text).with_context(broken),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Entries::new()),
            Err(error) => Err(error).with_context(broken),
        }
    }

    fn is_committed(&self, own: &str) -> bool {
        is_committed(&self.root, own)
    }

    fn pictures(&self) -> PathBuf {
        self.file.with_file_name("fix.pictures")
    }

    fn copies(&self) -> PathBuf {
        self.file.with_file_name("pictures")
    }

    fn swapped(&self) -> Result<Vec<Swapped>> {
        let file = self.pictures();
        let broken = || {
            format!(
                "{} is broken, and it names pictures that an earlier --fix left unfinished; look at them with git status and delete it",
                file.display()
            )
        };
        match std::fs::read(&file) {
            Ok(text) if text.is_empty() => Ok(Vec::new()),
            Ok(text) => serde_json::from_slice(&text).with_context(broken),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error).with_context(broken),
        }
    }

    fn note_pictures(&self, swaps: &[&Swap]) -> Result<()> {
        let copies = self.copies();
        std::fs::create_dir_all(&copies)
            .with_context(|| format!("cannot create {}", copies.display()))?;
        let mut all = Vec::new();
        for (at, swap) in swaps.iter().enumerate() {
            for (kind, bytes) in [("old", &swap.before), ("new", &swap.made)] {
                let copy = copies.join(format!("{at}.{kind}"));
                replace_without_gap(&copy, bytes)
                    .with_context(|| format!("cannot write {}", copy.display()))?;
            }
            all.push(Swapped {
                old: self.name_of(&swap.old),
                new: self.name_of(&swap.new),
                mode: mode_of(&swap.old),
                texts: swap.texts.iter().map(|path| self.name_of(path)).collect(),
            });
        }
        let file = self.pictures();
        replace_without_gap(&file, serde_json::to_string(&all)?)
            .with_context(|| format!("cannot write {}", file.display()))
    }

    fn clear_pictures(&self) -> Result<()> {
        let file = self.pictures();
        if !file.exists() {
            return Ok(());
        }
        rasp_write::discard(&file).with_context(|| {
            format!(
                "cannot delete {}, and the next --fix would undo the pictures that it names, so delete it",
                file.display()
            )
        })?;
        drop(std::fs::remove_dir_all(self.copies()));
        Ok(())
    }

    fn old_pictures_back(
        &self,
        swapped: &[Swapped],
        put_back: PutBack<'_>,
        stopping: bool,
    ) -> Result<Vec<String>> {
        let mut back = Vec::new();
        for (at, picture) in swapped.iter().enumerate() {
            let (shown, old) = self.path_of(&picture.old);
            let is_kept = !stopping && self.is_committed(&self.path_of(&picture.new).0);
            if !picture.is_inside() || is_kept || std::fs::symlink_metadata(&old).is_ok() {
                continue;
            }
            let copy = self.copies().join(format!("{at}.old"));
            let again =
                std::fs::read(&copy).and_then(|bytes| create(&old, &bytes, picture.mode, put_back));
            again.with_context(|| {
                format!(
                    "an earlier --fix was stopped, and rasp cannot put back {shown}, which is in {}",
                    copy.display()
                )
            })?;
            back.push(shown);
        }
        Ok(back)
    }

    fn new_pictures_away(&self, swapped: &[Swapped]) -> Result<()> {
        for (at, picture) in swapped.iter().enumerate() {
            let (shown, new) = self.path_of(&picture.new);
            let name = shown.rsplit('/').next().unwrap_or(&shown);
            let is_named = picture.texts.iter().any(|text| {
                let (_, text) = self.path_of(text);
                read_file(&text).ok().flatten().is_some_and(|text| {
                    super::pictures::is_named_in(&String::from_utf8_lossy(&text), name)
                })
            });
            if !picture.is_inside() || is_named {
                continue;
            }
            let copy = std::fs::read(self.copies().join(format!("{at}.new")));
            let is_ours = read_file(&new)
                .ok()
                .flatten()
                .is_some_and(|found| copy.is_ok_and(|copy| copy == found));
            if is_ours {
                rasp_write::discard(&new).with_context(|| {
                    format!("cannot delete {shown}, which an earlier --fix made")
                })?;
            }
        }
        Ok(())
    }

    fn put_back(&self, put_back: PutBack<'_>, stopping: bool) -> Result<Vec<String>> {
        let swapped = self.swapped()?;
        let back = self.old_pictures_back(&swapped, put_back, stopping)?;
        let mut notes = self.texts_back(put_back, stopping)?;
        self.new_pictures_away(&swapped)?;
        if !back.is_empty() {
            notes.push(format!(
                "rasp put {} back: {}",
                plural(back.len(), "picture"),
                named(&back)
            ));
        }
        if let Err(error) = self.clear_pictures() {
            notes.push(format!("{error:#}"));
        }
        Ok(notes)
    }

    fn keep(&self, name: &str, before: &str) -> std::io::Result<String> {
        let file = name.rsplit('/').next().unwrap_or(name);
        let place = self
            .file
            .with_file_name("kept")
            .join(digest(&[name, before]))
            .join(file);
        let made = std::fs::create_dir_all(place.parent().unwrap_or(&place));
        made.and_then(|()| replace_without_gap(&place, before))
            .map_err(|error| {
                let place = place.display();
                let why =
                    format!("its text from before the fix cannot be saved in {place}: {error}");
                std::io::Error::new(error.kind(), why)
            })?;
        Ok(relative(&place, &self.root))
    }

    fn texts_back(&self, put_back: PutBack<'_>, stopping: bool) -> Result<Vec<String>> {
        let mut back = Vec::new();
        let mut notes = Vec::new();
        let mut stuck = Entries::new();
        let mut why = Vec::new();
        let mut folders: BTreeSet<PathBuf> = BTreeSet::new();
        for (name, entry) in self.entries()? {
            if !is_inside(&name) || entry.written.is_empty() {
                continue;
            }
            let (shown, path) = self.path_of(&name);
            folders.extend(path.parent().map(Path::to_path_buf));
            let left = match read_file(&path) {
                Ok(Some(found)) if found == entry.before.as_bytes() => continue,
                Ok(Some(found)) if !entry.wrote(&found) => self.keep(&name, &entry.before).map(|kept| {
                    Some(if stopping {
                        format!("{shown} changed while rasp was checking its fixes, so rasp left it; the text from before the fixes is in {kept}")
                    } else {
                        format!("{shown} may hold a fix that an earlier run did not check, and it changed since; the text from before the fix is in {kept}")
                    })
                }),
                Ok(Some(_)) if !stopping && self.is_committed(&shown) => Ok(Some(format!(
                    "{shown} holds a fix of an earlier run that was stopped before it was checked, and it was committed since, so rasp left it"
                ))),
                Ok(Some(found)) => put_back(&path, Some(&found), entry.before.as_bytes()).map(|()| None),
                Ok(None) if stopping && create(&path, entry.before.as_bytes(), entry.mode, put_back).is_ok() => Ok(None),
                Ok(None) => self.keep(&name, &entry.before).map(|kept| {
                    Some(format!(
                        "{shown} held a fix of an earlier run that was stopped, and the file is gone now; the text from before the fix is in {kept}"
                    ))
                }),
                Err(error) => Err(error),
            };
            match left {
                Ok(None) => back.push(shown),
                Ok(Some(note)) => notes.push(note),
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
            self.save(&stuck)?;
            notes.insert(
                0,
                format!(
                    "an earlier --fix was stopped, and rasp cannot put back what it changed in {}",
                    why.join(", ")
                ),
            );
            bail!(notes.join("\nrasp: "));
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
        if let Err(error) = self.clear() {
            notes.push(format!("{error:#}"));
        }
        Ok(notes)
    }

    fn save(&self, entries: &Entries) -> Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot create {}", folder.display()))?;
        }
        replace_without_gap(&self.file, serde_json::to_string(entries)?)
            .with_context(|| format!("cannot write {}", self.file.display()))
    }

    fn note(&self, originals: &Files, next: &Files) -> Result<()> {
        let mut entries = self.entries()?;
        for (path, text) in next {
            let Some(before) = originals.get(path) else {
                continue;
            };
            let entry = entries.entry(self.name_of(path)).or_insert_with(|| Entry {
                before: before.clone(),
                mode: mode_of(path),
                written: BTreeSet::new(),
            });
            if text != before {
                _ = entry.written.insert(digest(&[text]));
            }
        }
        self.save(&entries)
    }

    fn clear_all(&self) -> Result<()> {
        let texts = self.clear();
        let pictures = self.clear_pictures();
        texts.and(pictures)
    }

    fn clear(&self) -> Result<()> {
        match rasp_write::discard(&self.file) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                File::create(&self.file).map(drop).with_context(|| {
                    format!(
                        "cannot delete {} ({error}), and the next --fix would undo the fixes that it names, so delete it",
                        self.file.display()
                    )
                })
            }
            _ => Ok(()),
        }
    }
}

fn warn(left: Result<()>) {
    if let Err(error) = left {
        progress(&format!("rasp: {error:#}"));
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
fn tell(text: &str) {
    if text.is_empty() {
        return;
    }
    let (told, wait) = std::sync::mpsc::channel();
    let shown = text.to_owned();
    let tell = move || {
        progress(&shown);
        _ = told.send(());
    };
    if std::thread::Builder::new().spawn(tell).is_err() {
        progress(text);
    }
    _ = wait.recv_timeout(Duration::from_secs(1));
}

fn drop_unfinished(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if rasp_write::is_staged(&entry.file_name()) {
            rasp_write::forget(&entry.path());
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

    fn kept(note: &str, root: &std::path::Path) -> String {
        let (_, place) = note.rsplit_once(" is in ").unwrap();
        std::fs::read_to_string(below(root, place)).unwrap()
    }

    #[test]
    fn a_journal_from_before_the_project_had_a_git_folder_is_still_read() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("a.html");
        let files = |text: &str| Files::from([(page.clone(), text.to_owned())]);
        let journal = Journal::open(dir.path()).unwrap();
        journal.note(&files("one"), &files("two")).unwrap();
        drop(journal);
        std::fs::write(&page, "two").unwrap();
        let made = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status();
        assert!(made.unwrap().success());
        assert!(unfinished(dir.path()));
        let journal = Journal::open(dir.path()).unwrap();
        assert!(Journal::open(dir.path()).is_err(), "one run at a time");
        drop(journal.recover().unwrap());
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "one");
        assert!(!unfinished(dir.path()));
    }

    fn noted(dir: &tempfile::TempDir) -> Journal {
        let page = dir.path().join("a.html");
        std::fs::write(&page, "two").unwrap();
        let files = |text: &str| Files::from([(page.clone(), text.to_owned())]);
        let journal = Journal::open(dir.path()).unwrap();
        journal.note(&files("one"), &files("two")).unwrap();
        journal
    }

    #[test]
    fn a_journal_that_is_emptied_undoes_nothing_and_one_that_stays_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let journal = noted(&dir);
        drop(std::fs::File::create(&journal.record.file).unwrap());
        assert!(!unfinished(dir.path()));
        assert_eq!(journal.recover().unwrap().len(), 0);
        let page = std::fs::read_to_string(dir.path().join("a.html")).unwrap();
        assert_eq!(page, "two");
        assert!(!journal.record.file.exists());
        journal.record.clear().unwrap();
        std::fs::create_dir_all(&journal.record.file).unwrap();
        let error = journal.record.clear().unwrap_err().to_string();
        assert!(error.contains("so delete it"), "{error}");
    }

    #[cfg(windows)]
    #[test]
    fn a_journal_that_another_program_holds_open_is_emptied() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let journal = noted(&dir);
        let held = std::fs::File::options()
            .read(true)
            .share_mode(3)
            .open(&journal.record.file)
            .unwrap();
        journal.clear(1);
        assert!(journal.record.file.exists(), "it cannot be deleted");
        assert!(!unfinished(dir.path()));
        drop(held);
    }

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
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(1);
        let half_file = std::fs::File::options().write(true).open(&half).unwrap();
        half_file.set_modified(long_ago).unwrap();
        drop(half_file);
        let busy = below(root, "src/.rasp-aB3dE7.tmp");
        std::fs::write(&busy, "tw").unwrap();
        std::fs::write(&own, "mine").unwrap();
        assert!(Journal::open(root).is_err(), "one run at a time");
        let notes = journal.recover().unwrap();
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert_eq!(kept(&notes[0], root), "one", "{notes:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "someone else");
        assert!(!half.exists(), "a half written file goes");
        assert!(busy.exists(), "one that may still be written stays");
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
        let in_the_way = journal
            .record
            .folder()
            .join("kept")
            .join(crate::audit::store::digest(&["b.html", "one"]));
        std::fs::create_dir_all(in_the_way.parent().unwrap()).unwrap();
        std::fs::write(&in_the_way, "").unwrap();
        let said = format!("{:#}", journal.recover().unwrap_err());
        assert!(said.contains("b.html: its text from before"), "{said}");
        assert!(said.contains("src/a.html held"), "still named: {said}");
        assert!(unfinished(root), "still to do");
        std::fs::remove_file(&in_the_way).unwrap();
        let notes = journal.recover().unwrap();
        assert_eq!(kept(&notes[0], root), "one", "a folder is there: {notes:?}");
        assert!(blocked.is_dir() && !unfinished(root), "done");
        std::fs::remove_dir(&blocked).unwrap();
        std::fs::write(&blocked, "two").unwrap();
        journal.note(&files("one"), &files("two")).unwrap();
        let notes = journal.recover().unwrap();
        let gone_note = notes.iter().find(|note| note.contains("src/a.html held"));
        assert_eq!(kept(gone_note.unwrap(), root), "one", "{notes:?}");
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
