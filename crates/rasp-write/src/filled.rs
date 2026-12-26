use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::own::Spans;

const TICK: Duration = Duration::from_millis(16);
const COARSE: Duration = Duration::from_secs(2);

fn is_whole(time: SystemTime) -> bool {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .is_ok_and(|since| since.subsec_nanos() == 0)
}

fn is_after(time: SystemTime, other: SystemTime) -> bool {
    let tick = if is_whole(time) { COARSE } else { TICK };
    time.checked_add(tick).is_none_or(|latest| latest >= other)
}

fn is_close(one: SystemTime, other: SystemTime) -> bool {
    is_after(one, other) && is_after(other, one)
}

#[cfg(unix)]
fn renamed(meta: &Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = Duration::from_secs(u64::try_from(meta.ctime()).ok()?);
    let nanos = Duration::from_nanos(u64::try_from(meta.ctime_nsec()).ok()?);
    let changed = SystemTime::UNIX_EPOCH.checked_add(seconds + nanos)?;
    (meta.modified().ok()? != changed).then_some(changed)
}

#[cfg(not(unix))]
const fn renamed(_: &Metadata) -> Option<SystemTime> {
    None
}

#[must_use]
pub fn kept_its_names(folder: &Path, since: SystemTime) -> bool {
    let modified = std::fs::metadata(folder).and_then(|meta| meta.modified());
    modified.is_ok_and(|modified| !is_after(modified, since) || is_explained(folder, since, since))
}

#[must_use]
pub fn is_explained(folder: &Path, from: SystemTime, before: SystemTime) -> bool {
    let Some(own) = Spans::of(folder) else {
        return false;
    };
    if own.reach(from) {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries
        .filter_map(|entry| entry.ok()?.metadata().ok())
        .flat_map(|meta| [meta.created().ok(), renamed(&meta)])
        .flatten()
        .filter(|named| *named > before && !own.hold(*named))
        .any(|named| is_close(named, own.end()) || own.reach(named))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use super::kept_its_names;

    fn kept(during: impl Fn(&Path)) -> bool {
        let dir = tempfile::tempdir().unwrap();
        for name in ["old", "log"] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        std::thread::sleep(Duration::from_millis(60));
        let since = SystemTime::now();
        std::thread::sleep(Duration::from_millis(20));
        during(dir.path());
        kept_its_names(dir.path(), since)
    }

    fn come_and_go(top: &Path) {
        fs::write(top.join("new"), "").unwrap();
        fs::remove_file(top.join("new")).unwrap();
    }

    fn later() {
        std::thread::sleep(Duration::from_millis(60));
    }

    #[test]
    fn only_a_name_that_is_still_there_explains_a_change_of_a_folder() {
        assert!(kept(|_| {}));
        assert!(!kept(come_and_go));
        assert!(kept(|top| fs::write(top.join("new"), "").unwrap()));
        assert!(kept(|top| {
            fs::write(top.join("new"), "").unwrap();
            later();
            fs::write(top.join("new"), "text").unwrap();
        }));
        assert!(!kept(|top| {
            fs::write(top.join("left"), "").unwrap();
            later();
            come_and_go(top);
            later();
            fs::write(top.join("left"), "text").unwrap();
            fs::write(top.join("log"), "text").unwrap();
        }));
    }

    #[test]
    fn a_name_that_was_there_before_the_look_explains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("neighbour"), "").unwrap();
        let since = SystemTime::now();
        come_and_go(dir.path());
        assert!(!kept_its_names(dir.path(), since));
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_was_given_to_another_file_explains_a_change_too() {
        assert!(kept(|top| {
            fs::write(top.join("new"), "text").unwrap();
            later();
            fs::rename(top.join("new"), top.join("old")).unwrap();
        }));
    }
}
