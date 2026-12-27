use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

static IS_ASKED: AtomicBool = AtomicBool::new(false);
static CHANGES: LazyLock<Mutex<HashMap<Place, Vec<Span>>>> = LazyLock::new(Mutex::default);

type Span = (SystemTime, SystemTime);

#[cfg(unix)]
type Place = (u64, u64);

#[cfg(not(unix))]
type Place = std::path::PathBuf;

#[cfg(unix)]
fn look(folder: &Path) -> Option<(Place, SystemTime)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(folder).ok()?;
    Some(((meta.dev(), meta.ino()), meta.modified().ok()?))
}

#[cfg(not(unix))]
fn look(folder: &Path) -> Option<(Place, SystemTime)> {
    let modified = std::fs::metadata(folder).ok()?.modified().ok()?;
    Some((std::fs::canonicalize(folder).ok()?, modified))
}

pub fn note_own_changes() {
    IS_ASKED.store(true, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy)]
pub struct Taken {
    pub from: SystemTime,
    pub to: SystemTime,
}

pub fn note_taken(path: &Path, taken: Taken) {
    if IS_ASKED.load(Ordering::Relaxed)
        && let Some((place, _)) = path.parent().and_then(look)
    {
        let mut changes = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        changes
            .entry(place)
            .or_default()
            .push((taken.from, taken.to));
    }
}

pub fn changing<T>(paths: &[&Path], change: impl FnOnce() -> T) -> T {
    if !IS_ASKED.load(Ordering::Relaxed) {
        return change();
    }
    let folders = || paths.iter().filter_map(|path| path.parent());
    let before: Vec<_> = folders().filter_map(look).collect();
    let changed = change();
    let after: HashMap<_, _> = folders().filter_map(look).collect();
    let mut changes = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    for (place, from) in before {
        if let Some(to) = after.get(&place).filter(|to| **to != from) {
            changes.entry(place).or_default().push((from, *to));
        }
    }
    drop(changes);
    changed
}

pub fn create_folders(folder: &Path) -> std::io::Result<()> {
    note_own_changes();
    let folder = std::path::absolute(folder)?;
    let missing = folder.ancestors().take_while(|folder| !folder.exists());
    let create = || std::fs::create_dir_all(&folder);
    match missing.last() {
        Some(first) => changing(&[first], create),
        None => create(),
    }
}

pub(crate) struct Spans {
    spans: Vec<Span>,
    now: SystemTime,
}

impl Spans {
    pub(crate) fn of(folder: &Path) -> Option<Self> {
        let (place, now) = look(folder)?;
        let changes = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut spans = changes.get(&place).cloned().unwrap_or_default();
        drop(changes);
        spans.sort_unstable();
        Some(Self { spans, now })
    }

    pub(crate) const fn end(&self) -> SystemTime {
        self.now
    }

    pub(crate) fn hold(&self, time: SystemTime) -> bool {
        self.spans
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&time))
    }

    pub(crate) fn reach(&self, from: SystemTime) -> bool {
        if from > self.now {
            return self.spans.iter().any(|(_, end)| *end == self.now);
        }
        let reached = self.spans.iter().fold(from, |reached, (start, end)| {
            if *start <= reached {
                reached.max(*end)
            } else {
                reached
            }
        });
        reached == self.now
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use super::{Spans, changing, look, note_own_changes};

    #[test]
    fn a_change_of_another_program_is_told_from_our_own() {
        note_own_changes();
        let dir = tempfile::tempdir().unwrap();
        let from = look(dir.path()).unwrap().1;
        let write = |name: &str| {
            std::thread::sleep(Duration::from_millis(20));
            fs::write(dir.path().join(name), "").unwrap();
        };
        let own = |name: &str| {
            let path = dir.path().join(name);
            changing(&[path.as_path(), Path::new("elsewhere/x")], || write(name));
        };
        let only_ours = || Spans::of(dir.path()).unwrap().reach(from);
        assert!(only_ours());
        own("a");
        own("b");
        assert!(only_ours());
        write("c");
        assert!(!only_ours());
        own("d");
        assert!(!only_ours());
    }
}
