use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::{Config, Event, EventKind, EventKindMask, PathOp, RecommendedWatcher, Watcher};
use rustc_hash::{FxHashMap, FxHashSet};
use tempfile::TempDir;

use super::stamp::{CLOCK_TICK, Mark, mark, nanos, was_after};

const LONGEST_WAIT: Duration = Duration::from_secs(2);
const MOST_SILENT: usize = 2;
const MOST_TOLD: usize = 200_000;
const BROAD: usize = 3;

static SILENT: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manner {
    Exact,
    Late,
    Merged,
}

impl Manner {
    pub(crate) const fn here() -> Self {
        if cfg!(windows) {
            Self::Late
        } else if cfg!(target_vendor = "apple") {
            Self::Merged
        } else {
            Self::Exact
        }
    }

    const fn rounds(self) -> usize {
        match self {
            Self::Late => 2,
            Self::Exact | Self::Merged => 1,
        }
    }

    const fn most_roots(self) -> usize {
        match self {
            Self::Merged => 12,
            Self::Exact | Self::Late => 64,
        }
    }

    pub(crate) fn alike(self, name: &str) -> String {
        match self {
            Self::Exact => name.to_owned(),
            Self::Late => name.to_lowercase(),
            Self::Merged if name.is_ascii() => name.to_ascii_lowercase(),
            Self::Merged => "\0".to_owned(),
        }
    }

    fn key(self, folder: &Path) -> String {
        let folder = folder.to_string_lossy();
        match self {
            Self::Exact => folder.into_owned(),
            Self::Late | Self::Merged => folder.to_lowercase(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Came,
    Went,
    MovedAway,
    MovedHere,
    Moved,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Folder,
    Unclear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) folder: usize,
    pub(crate) name: String,
    pub(crate) act: Act,
    pub(crate) kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Root {
    pub(crate) path: PathBuf,
    pub(crate) is_deep: bool,
}

const fn act(kind: EventKind) -> Option<(Act, Kind)> {
    Some(match kind {
        EventKind::Create(CreateKind::File) => (Act::Came, Kind::File),
        EventKind::Create(CreateKind::Folder) => (Act::Came, Kind::Folder),
        EventKind::Create(_) => (Act::Came, Kind::Unclear),
        EventKind::Remove(RemoveKind::File) => (Act::Went, Kind::File),
        EventKind::Remove(RemoveKind::Folder) => (Act::Went, Kind::Folder),
        EventKind::Remove(_) => (Act::Went, Kind::Unclear),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => (Act::MovedAway, Kind::Unclear),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => (Act::MovedHere, Kind::Unclear),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) | EventKind::Access(_) => {
            return None;
        }
        EventKind::Modify(ModifyKind::Name(_)) | EventKind::Any | EventKind::Other => {
            (Act::Moved, Kind::Unclear)
        }
        EventKind::Modify(_) => (Act::Text, Kind::Unclear),
    })
}

fn may_be_short(path: &str) -> bool {
    path.split('~')
        .skip(1)
        .any(|rest| rest.starts_with(|first: char| first.is_ascii_digit()))
}

#[derive(Debug)]
struct Heard {
    manner: Manner,
    room: String,
    roots: Vec<String>,
    folders: FxHashMap<String, usize>,
    told: Vec<Told>,
    marks: FxHashSet<String>,
    is_lost: bool,
    is_dead: bool,
}

impl Heard {
    fn new(manner: Manner, room: &Path) -> Self {
        Self {
            manner,
            room: manner.key(room),
            roots: Vec::new(),
            folders: FxHashMap::default(),
            told: Vec::new(),
            marks: FxHashSet::default(),
            is_lost: false,
            is_dead: false,
        }
    }

    fn lose(&mut self) {
        self.is_lost = true;
        self.told = Vec::new();
    }

    fn hear(&mut self, event: notify::Result<Event>) -> bool {
        let Ok(event) = event else {
            self.lose();
            return true;
        };
        if event.need_rescan() {
            self.lose();
            return true;
        }
        let Some((act, kind)) = act(event.kind) else {
            return false;
        };
        let mut is_awaited = false;
        for path in &event.paths {
            is_awaited |= self.hear_of(path, act, kind);
        }
        is_awaited
    }

    fn hear_of(&mut self, path: &Path, act: Act, kind: Kind) -> bool {
        let is_gone = matches!(act, Act::Went | Act::MovedAway | Act::Moved);
        if is_gone && self.roots.contains(&self.manner.key(path)) {
            self.is_dead = true;
            self.lose();
            return true;
        }
        let Some((folder, name)) = path.parent().zip(path.file_name()) else {
            return false;
        };
        let folder = self.manner.key(folder);
        if folder == self.room {
            return self.marks.insert(name.to_string_lossy().into_owned());
        }
        let Some(folder) = self.folders.get(&folder).copied() else {
            if self.manner == Manner::Late && self.is_below_a_short_name(&folder) {
                self.lose();
                return true;
            }
            return false;
        };
        if self.is_lost {
            return false;
        }
        if self.told.len() >= MOST_TOLD {
            self.lose();
            return true;
        }
        self.told.push(Told {
            folder,
            name: name.to_string_lossy().into_owned(),
            act,
            kind,
        });
        false
    }

    fn is_below_a_short_name(&self, folder: &str) -> bool {
        self.roots
            .iter()
            .filter_map(|root| folder.strip_prefix(root.as_str()))
            .any(may_be_short)
    }
}

#[derive(Debug)]
struct Shared {
    heard: Mutex<Heard>,
    news: Condvar,
}

impl Shared {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hear(&self, event: notify::Result<Event>) {
        if self.heard().hear(event) {
            self.news.notify_all();
        }
    }

    fn await_marks(&self, awaited: &[String], limit: Duration) -> Wait {
        let until = Instant::now() + limit;
        let mut heard = self.heard();
        loop {
            if heard.is_lost || heard.is_dead {
                return Wait::Lost;
            }
            if awaited.last().is_none_or(|last| heard.marks.contains(last)) {
                let is_whole = awaited.iter().all(|mark| heard.marks.contains(mark));
                heard.marks.clear();
                if is_whole {
                    return Wait::Over;
                }
                heard.lose();
                return Wait::Lost;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Wait::Silent;
            }
            heard = self
                .news
                .wait_timeout(heard, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Over,
    Lost,
    Silent,
}

#[derive(Debug)]
pub(crate) struct Ear {
    watcher: Option<RecommendedWatcher>,
    shared: Arc<Shared>,
    room: TempDir,
    roots: Vec<Root>,
    awaited: Vec<String>,
    marks: usize,
    manner: Manner,
}

impl Ear {
    pub(crate) fn new() -> Option<Self> {
        Self::of(Manner::here())
    }

    pub(crate) fn of(manner: Manner) -> Option<Self> {
        if SILENT.load(Ordering::Relaxed) >= MOST_SILENT {
            return None;
        }
        let mut ear = Self::unwatched(manner)?;
        let shared = Arc::clone(&ear.shared);
        let config = Config::default()
            .with_event_kinds(EventKindMask::CORE)
            .with_follow_symlinks(false)
            .with_windows_extended_information(true);
        let hear = move |event| shared.hear(event);
        ear.watcher = Some(RecommendedWatcher::new(hear, config).ok()?);
        Some(ear)
    }

    fn unwatched(manner: Manner) -> Option<Self> {
        let room = tempfile::Builder::new()
            .prefix(".rasp-")
            .suffix(".tmp")
            .tempdir()
            .ok()?;
        let place = std::fs::canonicalize(room.path()).ok()?;
        Some(Self {
            watcher: None,
            shared: Arc::new(Shared {
                heard: Mutex::new(Heard::new(manner, &place)),
                news: Condvar::new(),
            }),
            room,
            roots: Vec::new(),
            awaited: Vec::new(),
            marks: 0,
            manner,
        })
    }

    pub(crate) const fn manner(&self) -> Manner {
        self.manner
    }

    pub(crate) fn listen(&mut self, mut wanted: Vec<Root>) -> bool {
        let is_new = self.roots.is_empty();
        let mut fresh: Vec<Root> = Vec::new();
        wanted.sort_by_key(|root| (root.path.components().count(), !root.is_deep));
        for root in wanted {
            let is_covered = |known: &Root| {
                known.path == root.path && (known.is_deep || !root.is_deep)
                    || known.is_deep && root.path.starts_with(&known.path)
            };
            if !self.roots.iter().chain(&fresh).any(is_covered) {
                fresh.push(root);
            }
        }
        if fresh.is_empty() {
            return true;
        }
        let Ok(room) = std::fs::canonicalize(self.room.path()) else {
            return false;
        };
        if self.roots.len() + fresh.len() > self.manner.most_roots()
            || !fresh.iter().all(|root| is_heard_with(&root.path, &room))
        {
            return false;
        }
        let ops = is_new
            .then(|| PathOp::watch_non_recursive(room))
            .into_iter()
            .chain(fresh.iter().map(|root| {
                if root.is_deep {
                    PathOp::watch_recursive(&root.path)
                } else {
                    PathOp::watch_non_recursive(&root.path)
                }
            }))
            .collect();
        let keys = fresh.iter().map(|root| self.manner.key(&root.path));
        self.shared.heard().roots.extend(keys);
        self.roots.extend(fresh);
        if let Some(watcher) = &mut self.watcher
            && watcher.update_paths(ops).is_err()
        {
            self.shared.heard().is_dead = true;
            return false;
        }
        self.leave_a_mark()
    }

    pub(crate) fn folder(&self, folder: &Path) -> Option<usize> {
        if self.manner == Manner::Merged && folder.to_str().is_none_or(|folder| !folder.is_ascii())
        {
            return None;
        }
        let mut heard = self.shared.heard();
        let next = heard.folders.len();
        let key = self.manner.key(folder);
        Some(*heard.folders.entry(key).or_insert(next))
    }

    fn leave_a_mark(&mut self) -> bool {
        self.marks += 1;
        let name = self.marks.to_string();
        let is_made = std::fs::File::create_new(self.room.path().join(&name)).is_ok();
        self.awaited.push(name);
        is_made
    }

    fn has_caught_up(&mut self, limit: Duration) -> bool {
        for _ in 0..self.manner.rounds() {
            if !self.leave_a_mark() {
                return false;
            }
            let awaited = std::mem::take(&mut self.awaited);
            match self.shared.await_marks(&awaited, limit) {
                Wait::Over => {}
                Wait::Lost => return false,
                Wait::Silent => {
                    _ = SILENT.fetch_add(1, Ordering::Relaxed);
                    self.shared.heard().is_dead = true;
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn take(&mut self) -> Option<Vec<Told>> {
        (self.roots.is_empty() || self.has_caught_up(LONGEST_WAIT))
            .then(|| self.take_what_came())
            .flatten()
    }

    pub(crate) fn take_what_came(&self) -> Option<Vec<Told>> {
        let mut heard = self.shared.heard();
        let told = std::mem::take(&mut heard.told);
        (!heard.is_lost && !heard.is_dead).then_some(told)
    }

    pub(crate) fn begin_again(&self) -> bool {
        let mut heard = self.shared.heard();
        heard.is_lost = false;
        heard.told.clear();
        !heard.is_dead
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        if cfg!(windows)
            && let Some(watcher) = &mut self.watcher
        {
            for watched in watcher.watched_paths().unwrap_or_default() {
                drop(watcher.unwatch(&watched.path));
            }
        }
    }
}

fn is_heard_with(root: &Path, marks: &Path) -> bool {
    is_on_a_disk(root) && is_beside(root, marks)
}

#[cfg(windows)]
fn is_on_a_disk(root: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(
        root.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    )
}

#[cfg(not(windows))]
fn is_on_a_disk(root: &Path) -> bool {
    super::keeps_folder_times(root)
}

#[cfg(unix)]
fn is_beside(root: &Path, marks: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let disk = |path: &Path| std::fs::metadata(path).ok().map(|meta| meta.dev());
    cfg!(target_os = "linux") || disk(root) == disk(marks)
}

#[cfg(not(unix))]
const fn is_beside(_root: &Path, _marks: &Path) -> bool {
    true
}

fn is_broad(manner: Manner, folder: &Path) -> bool {
    manner == Manner::Merged && folder.components().count() <= BROAD
}

pub(super) fn roots(folders: &[PathBuf], here: &Path, manner: Manner) -> Vec<Root> {
    let is_below = |folder: &&PathBuf| folder.starts_with(here) && folder.as_path() != here;
    let is_deep = !is_broad(manner, here) && folders.iter().any(|folder| is_below(&folder));
    let deep = is_deep.then(|| Root {
        path: here.to_path_buf(),
        is_deep,
    });
    let is_apart = |folder: &&PathBuf| {
        let is_told_already = is_deep && folder.starts_with(here);
        !is_told_already && !is_broad(manner, folder)
    };
    let mut others: Vec<&PathBuf> = folders.iter().filter(is_apart).collect();
    others.sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
    deep.into_iter()
        .chain(others.into_iter().map(|path| Root {
            path: path.clone(),
            is_deep: false,
        }))
        .take(manner.most_roots())
        .collect()
}

pub(super) fn covers(roots: &[Root], folder: &Path) -> bool {
    roots
        .iter()
        .any(|root| root.path == folder || root.is_deep && folder.starts_with(&root.path))
}

pub(crate) fn is_as_before(folder: &Path, before: Mark, since: SystemTime) -> bool {
    mark(folder) == before && !was_after(before, nanos(since).saturating_sub(CLOCK_TICK))
}

pub(crate) fn was_put_back(
    folder: &Path,
    before: Mark,
    since: SystemTime,
    has_moved: bool,
) -> bool {
    let now = mark(folder);
    !now.is_of_the_same_file(before)
        || has_moved && was_after(now, nanos(since).saturating_sub(CLOCK_TICK))
}

#[cfg(test)]
pub(crate) mod recorded {
    use std::collections::VecDeque;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use notify::event::{CreateKind, DataChange, Flag, ModifyKind, RemoveKind, RenameMode};
    use notify::{Event, EventKind};

    use super::{Ear, Manner};

    pub(crate) const CAME: EventKind = EventKind::Create(CreateKind::File);
    pub(crate) const CAME_AS_FOLDER: EventKind = EventKind::Create(CreateKind::Folder);
    pub(crate) const WENT: EventKind = EventKind::Remove(RemoveKind::File);
    pub(crate) const WENT_AS_FOLDER: EventKind = EventKind::Remove(RemoveKind::Folder);
    pub(crate) const FROM: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::From));
    pub(crate) const TO: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::To));
    pub(crate) const MOVED: EventKind = EventKind::Modify(ModifyKind::Name(RenameMode::Any));
    pub(crate) const TEXT: EventKind = EventKind::Modify(ModifyKind::Data(DataChange::Content));
    pub(crate) const OVERFLOW: EventKind = EventKind::Other;

    type Batches = Arc<Mutex<VecDeque<Vec<Event>>>>;

    pub(crate) struct Script(Batches);

    impl Script {
        pub(crate) fn say(&self, top: &Path, told: &[(EventKind, &str)]) {
            let top = top.canonicalize().unwrap();
            let events = told.iter().map(|(kind, name)| {
                let event = Event::new(*kind).add_path(top.join(name));
                if *kind == OVERFLOW {
                    event.set_flag(Flag::Rescan)
                } else {
                    event
                }
            });
            self.0.lock().unwrap().push_back(events.collect());
        }
    }

    pub(crate) fn ear(manner: Manner) -> (Ear, Script) {
        let ear = Ear::unwatched(manner).unwrap();
        let batches = Batches::default();
        let script = Script(Arc::clone(&batches));
        let shared = Arc::clone(&ear.shared);
        let room = ear.room.path().canonicalize().unwrap();
        drop(std::thread::spawn(move || {
            let mut next = 1;
            while room.is_dir() {
                let mark = room.join(next.to_string());
                if !mark.exists() {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                let batch = batches.lock().unwrap().pop_front();
                for event in batch.into_iter().flatten() {
                    shared.hear(Ok(event));
                }
                shared.hear(Ok(Event::new(CAME).add_path(mark)));
                next += 1;
            }
        }));
        (ear, script)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use notify::Event;

    use super::recorded::{CAME, FROM, MOVED, OVERFLOW, TEXT, WENT, WENT_AS_FOLDER, ear};
    use super::{Act, Ear, Heard, Kind, Manner, Root, Told, covers, roots};

    const DEEP: bool = true;

    fn root(path: &Path, is_deep: bool) -> Root {
        Root {
            path: path.canonicalize().unwrap(),
            is_deep,
        }
    }

    fn acts(told: &[Told], name: &str) -> Vec<Act> {
        let of_it = told.iter().filter(|told| told.name == name);
        of_it.map(|told| told.act).collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_real_listener_tells_what_came_and_went_before_it_is_asked() {
        for manner in [Manner::Late, Manner::Merged] {
            let dir = tempfile::tempdir().unwrap();
            let deep = dir.path().join("src/deep");
            std::fs::create_dir_all(&deep).unwrap();
            std::fs::create_dir_all(dir.path().join("target")).unwrap();
            let mut ear = Ear::of(manner).unwrap();
            let id = ear.folder(&deep.canonicalize().unwrap()).unwrap();
            assert!(ear.listen(vec![root(dir.path(), DEEP)]));
            for round in 0..20 {
                std::fs::write(dir.path().join("target/noise"), "").unwrap();
                std::fs::write(deep.join("new"), "").unwrap();
                std::fs::remove_file(deep.join("new")).unwrap();
                let told = ear.take().unwrap();
                assert!(told.iter().all(|told| told.folder == id), "{told:?}");
                let acts = acts(&told, "new");
                assert_eq!(acts.first(), Some(&Act::Came), "{round}: {told:?}");
                assert_eq!(acts.last(), Some(&Act::Went), "{round}: {told:?}");
            }
            assert_eq!(ear.take(), Some(Vec::new()));
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn a_folder_is_free_to_move_once_nobody_listens_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let (deep, old) = (dir.path().join("deep"), dir.path().join("old"));
        std::fs::create_dir_all(deep.join("er")).unwrap();
        for round in 0..50 {
            let mut ear = Ear::of(Manner::here()).unwrap();
            let folders = [dir.path(), &deep, &deep.join("er")];
            assert!(ear.listen(folders.map(|folder| root(folder, !DEEP)).to_vec()));
            drop(ear);
            if let Err(error) = std::fs::rename(&deep, &old) {
                panic!("round {round}: {error}");
            }
            std::fs::rename(&old, &deep).unwrap();
        }
    }

    #[test]
    fn what_comes_late_is_awaited_in_every_round() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ear, script) = ear(Manner::Late);
        let id = ear.folder(&dir.path().canonicalize().unwrap()).unwrap();
        assert!(ear.listen(vec![root(dir.path(), DEEP)]));
        assert_eq!(ear.take(), Some(Vec::new()));
        script.say(dir.path(), &[(CAME, "a"), (TEXT, "a")]);
        script.say(dir.path(), &[(WENT, "a")]);
        let told = ear.take().unwrap();
        assert_eq!(acts(&told, "a"), [Act::Came, Act::Text, Act::Went]);
        assert!(told.iter().all(|told| told.folder == id));
        assert_eq!(told.first().unwrap().kind, Kind::File);
    }

    #[test]
    fn an_overflow_loses_everything_until_a_new_start() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ear, script) = ear(Manner::Late);
        _ = ear.folder(&dir.path().canonicalize().unwrap()).unwrap();
        assert!(ear.listen(vec![root(dir.path(), DEEP)]));
        assert_eq!(ear.take(), Some(Vec::new()));
        script.say(dir.path(), &[(CAME, "a"), (OVERFLOW, ""), (CAME, "b")]);
        assert_eq!(ear.take(), None);
        assert_eq!(ear.take(), None);
        assert!(ear.begin_again());
        script.say(dir.path(), &[(CAME, "c")]);
        assert_eq!(acts(&ear.take().unwrap(), "c"), [Act::Came]);
    }

    #[test]
    fn silence_and_an_unheard_beginning_are_no_answer() {
        let dir = tempfile::tempdir().unwrap();
        let soon = Duration::from_millis(20);
        let mut silent = Ear::unwatched(Manner::Merged).unwrap();
        assert!(silent.listen(vec![root(dir.path(), DEEP)]));
        assert!(!silent.has_caught_up(soon));
        assert!(!silent.begin_again());

        let mut deaf_at_first = Ear::unwatched(Manner::Merged).unwrap();
        assert!(deaf_at_first.listen(vec![root(dir.path(), DEEP)]));
        let room = deaf_at_first.room.path().canonicalize().unwrap();
        let second = Event::new(CAME).add_path(room.join("2"));
        deaf_at_first.shared.hear(Ok(second));
        assert_eq!(deaf_at_first.take(), None);
        assert_eq!(deaf_at_first.take_what_came(), None);
    }

    fn heard(manner: Manner, told: &[(notify::EventKind, &str)]) -> Heard {
        let mut heard = Heard::new(manner, Path::new("/room"));
        heard.roots.push("/top".to_owned());
        _ = heard.folders.insert("/top/src".to_owned(), 7);
        for (kind, path) in told {
            _ = heard.hear(Ok(Event::new(*kind).add_path(PathBuf::from(path))));
        }
        heard
    }

    #[test]
    fn only_the_names_in_the_wanted_folders_are_kept() {
        let told = heard(
            Manner::Late,
            &[
                (CAME, "/top/target/a"),
                (CAME, "/top/src/deep/a"),
                (TEXT, "/top/src"),
                (FROM, "/top/SRC/a"),
            ],
        );
        assert!(!told.is_lost);
        let only = Told {
            folder: 7,
            name: "a".to_owned(),
            act: Act::MovedAway,
            kind: Kind::Unclear,
        };
        assert_eq!(told.told, [only]);
    }

    #[test]
    fn a_folder_that_goes_away_or_has_a_short_name_is_not_known() {
        for gone in [WENT_AS_FOLDER, FROM, MOVED] {
            let told = heard(Manner::Late, &[(gone, "/top")]);
            assert!(told.is_dead && told.is_lost);
        }
        assert!(!heard(Manner::Merged, &[(CAME, "/top"), (TEXT, "/top")]).is_lost);
        assert!(heard(Manner::Late, &[(WENT, "/top/LONGNA~1/a")]).is_lost);
        assert!(!heard(Manner::Late, &[(WENT, "/top/backup~/a")]).is_lost);
        assert!(!heard(Manner::Merged, &[(WENT, "/top/LONGNA~1/a")]).is_lost);
        let error = notify::Error::generic("gone");
        let mut told = heard(Manner::Late, &[(CAME, "/top/src/a")]);
        assert!(told.hear(Err(error)));
        assert!(told.is_lost && told.told.is_empty());
    }

    #[test]
    fn folders_below_here_need_one_listener_and_broad_ones_none() {
        let all = [
            "/",
            "/Users",
            "/Users/a/b",
            "/Users/a/b/top",
            "/Users/a/b/top/src/x",
            "/Users/a/.config/x",
        ];
        let all: Vec<PathBuf> = all.iter().map(PathBuf::from).collect();
        let here = Path::new("/Users/a/b/top");
        let paths = |roots: &[Root]| -> Vec<(String, bool)> {
            let shown = |root: &Root| (root.path.display().to_string(), root.is_deep);
            roots.iter().map(shown).collect()
        };
        let few = roots(&all, here, Manner::Merged);
        let wanted = [
            ("/Users/a/b/top", true),
            ("/Users/a/.config/x", false),
            ("/Users/a/b", false),
        ];
        assert_eq!(
            paths(&few),
            wanted.map(|(path, deep)| (path.to_owned(), deep))
        );
        assert_eq!(roots(&all, here, Manner::Late).len(), 5);
        assert!(covers(&few, Path::new("/Users/a/b/top/src/x")));
        assert!(!covers(&few, Path::new("/Users/a/b/other")));
        assert!(!covers(&few, Path::new("/")));
    }
}
