use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime};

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

#[cfg(unix)]
fn changed(meta: &Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = Duration::from_secs(u64::try_from(meta.ctime()).ok()?);
    let nanos = Duration::from_nanos(u64::try_from(meta.ctime_nsec()).ok()?);
    SystemTime::UNIX_EPOCH.checked_add(seconds + nanos)
}

#[cfg(not(unix))]
const fn changed(_: &Metadata) -> Option<SystemTime> {
    None
}

#[must_use]
pub fn names_changed_since(folder: &Path, since: SystemTime) -> bool {
    std::fs::metadata(folder)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| is_after(modified, since))
}

#[must_use]
pub fn was_filled_since(folder: &Path, since: SystemTime) -> bool {
    let filled = std::fs::metadata(folder).and_then(|meta| meta.modified());
    let Some((filled, entries)) = filled.ok().zip(std::fs::read_dir(folder).ok()) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let Ok(meta) = entry.metadata() else {
            return false;
        };
        let was_named = || {
            let changed = changed(&meta)?;
            Some(is_after(changed, filled) && !is_after(meta.modified().ok()?, filled))
        };
        meta.created().is_ok_and(|created| is_after(created, since))
            || was_named().unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use super::{names_changed_since, was_filled_since};

    fn after(during: impl Fn(&Path)) -> (bool, bool) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("old"), "").unwrap();
        std::thread::sleep(Duration::from_millis(60));
        let since = SystemTime::now();
        during(dir.path());
        (
            names_changed_since(dir.path(), since),
            was_filled_since(dir.path(), since),
        )
    }

    #[test]
    fn only_a_name_that_is_still_there_explains_a_change_of_a_folder() {
        assert_eq!(after(|_| {}), (false, false));
        let come_and_go = |top: &Path| {
            fs::write(top.join("new"), "").unwrap();
            fs::remove_file(top.join("new")).unwrap();
        };
        assert_eq!(after(come_and_go), (true, false));
        assert_eq!(
            after(|top| fs::write(top.join("new"), "").unwrap()),
            (true, true)
        );
        assert_eq!(
            after(|top| {
                come_and_go(top);
                fs::write(top.join("old"), "text").unwrap();
            }),
            (true, false)
        );
    }
}
