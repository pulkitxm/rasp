use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

#[cfg(all(test, unix))]
use notify::NullWatcher as System;
#[cfg(not(all(test, unix)))]
use notify::RecommendedWatcher as System;
use notify::event::{AccessKind, AccessMode, CreateKind, EventKind, ModifyKind, RemoveKind};
use notify::{self, Config, Event, EventHandler, EventKindMask, RecursiveMode, Watcher};

use super::open_files::OpenFiles;

static WRITTEN_TO: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

static CAME_OR_WENT: Mutex<BTreeMap<PathBuf, bool>> = Mutex::new(BTreeMap::new());

const TELLS_THE_END: bool = cfg!(any(target_os = "linux", target_os = "android"));
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
const QUIET: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub(super) struct Listening(System);

fn written_to() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    WRITTEN_TO.lock().unwrap_or_else(PoisonError::into_inner)
}

fn follow(event: &Event) {
    if event.need_rescan() {
        written_to().clear();
        return;
    }
    let starts = match event.kind {
        EventKind::Modify(ModifyKind::Data(_)) => true,
        EventKind::Access(AccessKind::Close(AccessMode::Write))
        | EventKind::Modify(ModifyKind::Name(_))
        | EventKind::Create(_)
        | EventKind::Remove(_) => false,
        _ => return,
    };
    let mut open = written_to();
    for path in &event.paths {
        if !starts {
            _ = open.remove(path);
        } else if !open.contains(path) {
            _ = open.insert(path.clone());
        }
    }
}

fn came_or_went() -> MutexGuard<'static, BTreeMap<PathBuf, bool>> {
    CAME_OR_WENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn follow_names(event: &Event) {
    if event.need_rescan() {
        came_or_went().clear();
        return;
    }
    let is_folder = match event.kind {
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => Some(true),
        EventKind::Create(CreateKind::File) | EventKind::Remove(RemoveKind::File) => Some(false),
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)) => {
            None
        }
        _ => return,
    };
    let mut known = came_or_went();
    for path in &event.paths {
        let may_be_folder = known.entry(path.clone()).or_insert(true);
        *may_be_folder = is_folder.unwrap_or(*may_be_folder);
    }
    drop(known);
}

#[cfg(all(test, unix, feature = "js", feature = "python"))]
pub(super) fn tell_names(paths: &[PathBuf]) {
    let renamed = EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Any));
    let event = Event::new(renamed);
    let event = paths.iter().cloned().fold(event, Event::add_path);
    follow_names(&event);
}

pub(super) fn forget_name(path: &Path) {
    _ = came_or_went().remove(path);
}

pub(super) fn that_came_or_went(paths: &BTreeSet<PathBuf>) -> BTreeMap<PathBuf, bool> {
    let mut known = came_or_went();
    paths
        .iter()
        .filter_map(|path| known.remove_entry(path))
        .collect()
}

impl Watcher for Listening {
    fn new<F: EventHandler>(mut handler: F, config: Config) -> notify::Result<Self> {
        let listen = move |event: notify::Result<Event>| {
            if TELLS_THE_END && let Ok(event) = &event {
                follow(event);
            }
            if let Ok(event) = &event {
                follow_names(event);
            }
            handler.handle_event(event);
        };
        let config = config.with_event_kinds(EventKindMask::CORE | EventKindMask::ACCESS_CLOSE);
        System::new(listen, config).map(Self)
    }

    fn watch(&mut self, path: &Path, mode: RecursiveMode) -> notify::Result<()> {
        self.0.watch(path, mode)
    }

    fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
        self.0.unwatch(path)
    }

    fn kind() -> notify::WatcherKind {
        System::kind()
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
pub(super) fn tell(path: &Path, is_open: bool) {
    let mut open = written_to();
    _ = if is_open {
        open.insert(path.to_path_buf())
    } else {
        open.remove(path)
    };
}

fn changed_within(path: &Path, time: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < time))
}

pub(super) fn not_done(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let (mut files, pause) = if TELLS_THE_END {
        (files & &written_to(), LONGEST_PAUSE)
    } else {
        (files.clone(), QUIET)
    };
    files.retain(|file| changed_within(file, pause));
    files
}

pub(super) fn being_written(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut open = not_done(files);
    if TELLS_THE_END && !files.is_empty() {
        let handles = OpenFiles::now();
        let can_be_written = |file: &&PathBuf| handles.can_be_written(file);
        open.extend(files.iter().filter(can_be_written).cloned());
    }
    open
}

pub(super) fn is_being_written(file: &Path) -> bool {
    if TELLS_THE_END {
        OpenFiles::from_now_on().can_be_written(file)
    } else {
        changed_within(file, QUIET)
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "android")))]
mod tests {
    use std::io::Read as _;
    use std::process::{Command, Stdio};

    use notify::event::{DataChange, RenameMode};

    use super::*;

    fn is_open(path: &Path) -> bool {
        being_written(&BTreeSet::from([path.to_path_buf()])).contains(path)
    }

    #[test]
    fn a_file_is_open_from_its_first_write_until_it_is_closed_or_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("a");
        std::fs::write(&path, "a").unwrap();
        let tell = |kind| follow(&Event::new(kind).add_path(path.clone()));
        let write = EventKind::Modify(ModifyKind::Data(DataChange::Any));
        for end in [
            EventKind::Access(AccessKind::Close(AccessMode::Write)),
            EventKind::Create(CreateKind::File),
        ] {
            assert!(!is_open(&path));
            tell(write);
            assert!(is_open(&path));
            tell(end);
        }
        assert!(!is_open(&path));
        tell(write);
        let long_ago = std::time::SystemTime::now() - LONGEST_PAUSE;
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(long_ago).unwrap();
        assert!(!is_open(&path));
    }

    #[test]
    fn a_name_that_came_or_went_is_told_once() {
        let folder = tempfile::tempdir().unwrap();
        let [saved, moved, made] = ["a", "b", "c"].map(|name| folder.path().join(name));
        let tell = |kind, path: &Path| follow_names(&Event::new(kind).add_path(path.into()));
        let renamed = EventKind::Modify(ModifyKind::Name(RenameMode::Any));
        tell(EventKind::Modify(ModifyKind::Data(DataChange::Any)), &saved);
        tell(renamed, &moved);
        tell(EventKind::Create(CreateKind::File), &made);
        tell(renamed, &made);
        let all = BTreeSet::from([saved, moved.clone(), made.clone()]);
        let told = BTreeMap::from([(moved, true), (made, false)]);
        assert_eq!(that_came_or_went(&all), told);
        assert_eq!(that_came_or_went(&all), BTreeMap::new());
    }

    #[test]
    fn a_program_that_can_still_write_to_a_file_is_found() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let [path, moved, link] = ["a", "b", "c"].map(|name| folder.join(name));
        std::fs::write(&path, "a").unwrap();
        let reader = std::fs::File::open(&path).unwrap();
        assert!(!is_open(&path));
        drop(reader);
        let mut writer = Command::new("sh")
            .args(["-c", "exec 3>>\"$0\"; echo; read -r line; true"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = [0];
        writer
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut ready)
            .unwrap();
        assert!(is_open(&path));
        std::fs::rename(&path, &moved).unwrap();
        assert!(is_open(&moved));
        std::fs::hard_link(&moved, &link).unwrap();
        assert!(is_open(&link));
        std::fs::remove_file(&moved).unwrap();
        assert!(is_open(&link));
        std::fs::hard_link(&link, &moved).unwrap();
        assert!(is_being_written(&link));
        drop(writer.stdin.take());
        assert!(writer.wait().unwrap().success());
        assert!(!is_being_written(&link));
        assert!(!is_open(&moved) && !is_open(&link));
    }
}
