use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use notify_debouncer_mini::notify::event::{AccessKind, AccessMode, EventKind, ModifyKind};
use notify_debouncer_mini::notify::{
    self, Config, Event, EventHandler, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher,
};

static WRITTEN_TO: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

pub(super) const TELLS_THE_END: bool = cfg!(any(target_os = "linux", target_os = "android"));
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

pub(super) fn is_open(path: &Path) -> bool {
    if TELLS_THE_END && !written_to().contains(path) {
        return false;
    }
    let most = if TELLS_THE_END { LONGEST_PAUSE } else { QUIET };
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < most))
}

#[cfg(all(test, any(target_os = "linux", target_os = "android")))]
mod tests {
    use notify::event::{CreateKind, DataChange};

    use super::*;

    #[test]
    fn a_file_is_open_from_its_first_write_until_it_is_closed_or_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a");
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
}
