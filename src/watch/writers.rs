use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use notify_debouncer_mini::notify::event::{AccessKind, AccessMode, EventKind, ModifyKind};
use notify_debouncer_mini::notify::{
    self, Config, Event, EventHandler, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher,
};
#[cfg(any(target_os = "linux", target_os = "android"))]
use rayon::prelude::*;

static WRITTEN_TO: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

const TELLS_THE_END: bool = cfg!(any(target_os = "linux", target_os = "android"));
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
const QUIET: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub(super) struct Listening(RecommendedWatcher);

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

impl Watcher for Listening {
    fn new<F: EventHandler>(mut handler: F, config: Config) -> notify::Result<Self> {
        let listen = move |event: notify::Result<Event>| {
            if TELLS_THE_END && let Ok(event) = &event {
                follow(event);
            }
            handler.handle_event(event);
        };
        let config = config.with_event_kinds(EventKindMask::CORE | EventKindMask::ACCESS_CLOSE);
        RecommendedWatcher::new(listen, config).map(Self)
    }

    fn watch(&mut self, path: &Path, mode: RecursiveMode) -> notify::Result<()> {
        self.0.watch(path, mode)
    }

    fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
        self.0.unwatch(path)
    }

    fn kind() -> notify::WatcherKind {
        RecommendedWatcher::kind()
    }
}

fn changed_within(path: &Path, time: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < time))
}

pub(super) fn being_written(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    if !TELLS_THE_END {
        return files
            .iter()
            .filter(|file| changed_within(file, QUIET))
            .cloned()
            .collect();
    }
    let mut open = files & &written_to();
    open.retain(|file| changed_within(file, LONGEST_PAUSE));
    open.extend(open_for_writing(files));
    open
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn open_for_writing(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    use std::collections::BTreeMap;
    use std::os::unix::fs::MetadataExt as _;

    let linked: BTreeMap<(u64, u64), &PathBuf> = files
        .iter()
        .filter_map(|file| {
            let meta = std::fs::metadata(file).ok()?;
            (meta.nlink() > 1).then_some(((meta.dev(), meta.ino()), file))
        })
        .collect();
    let find = |target: &Path, handle: &Path| {
        files.get(target).or_else(|| {
            if linked.is_empty() || !target.is_absolute() || target.starts_with("/dev") {
                return None;
            }
            let meta = std::fs::metadata(handle).ok()?;
            linked.get(&(meta.dev(), meta.ino())).copied()
        })
    };
    let processes: Vec<PathBuf> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
        })
        .map(|entry| entry.path())
        .collect();
    processes
        .par_iter()
        .flat_map_iter(|process| {
            let handles = std::fs::read_dir(process.join("fd")).into_iter().flatten();
            handles.flatten().filter_map(|handle| {
                let path = handle.path();
                let file = find(&std::fs::read_link(&path).ok()?, &path)?;
                let info = process.join("fdinfo").join(handle.file_name());
                writes(&std::fs::read_to_string(info).ok()?).then(|| file.clone())
            })
        })
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn writes(info: &str) -> bool {
    info.lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .and_then(|flags| flags.trim().chars().next_back())
        .is_some_and(|mode| !matches!(mode, '0' | '4'))
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn open_for_writing(_: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    BTreeSet::new()
}

#[cfg(all(test, any(target_os = "linux", target_os = "android")))]
mod tests {
    use notify::event::{CreateKind, DataChange};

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
        assert!(is_open(&path));
        drop(file);
        assert!(!is_open(&path));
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
        let writer = std::fs::File::options().append(true).open(&path).unwrap();
        assert!(is_open(&path));
        std::fs::rename(&path, &moved).unwrap();
        assert!(is_open(&moved));
        std::fs::hard_link(&moved, &link).unwrap();
        assert!(is_open(&link));
        drop(writer);
        assert!(!is_open(&moved) && !is_open(&link));
    }
}
