use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::own::{Spans, Taken};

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
    modified.is_ok_and(|modified| {
        let from = since.checked_sub(TICK).unwrap_or(since);
        !is_after(modified, since) || is_explained(folder, from, since)
    })
}

pub fn take_away(path: &Path, take: impl FnOnce()) -> Option<Taken> {
    let folder = path.parent()?;
    let modified = || std::fs::metadata(folder).ok()?.modified().ok();
    let before = modified();
    let is_there = || path.symlink_metadata().is_ok();
    let was_there = is_there();
    let is_last = |named: &SystemTime| before.is_some_and(|before| is_close(*named, before));
    let is_known =
        was_there && names(folder).is_some_and(|mut all| all.any(|named| is_last(&named)));
    take();
    if !was_there || is_there() {
        return None;
    }
    Some(Taken {
        from: if is_known {
            SystemTime::UNIX_EPOCH
        } else {
            before?
        },
        to: modified()?,
    })
}

fn names(folder: &Path) -> Option<impl Iterator<Item = SystemTime>> {
    let entries = crate::list(folder).ok()?;
    Some(
        entries
            .into_iter()
            .filter_map(|entry| entry.metadata().ok())
            .flat_map(|meta| [meta.created().ok(), renamed(&meta)])
            .flatten(),
    )
}

#[must_use]
pub fn is_our_own_change(folder: &Path, from: SystemTime) -> bool {
    Spans::of(folder).is_some_and(|own| own.reach(from))
}

#[must_use]
pub fn is_explained(folder: &Path, from: SystemTime, before: SystemTime) -> bool {
    let Some(own) = Spans::of(folder) else {
        return false;
    };
    if own.reach(from) {
        return true;
    }
    names(folder)
        .into_iter()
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

    #[test]
    fn a_folder_of_our_own_right_before_the_first_look_is_no_change() {
        let kept_after = |create: fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            later();
            create(&dir.path().join("cache/deep"));
            let modified = fs::metadata(dir.path()).unwrap().modified().unwrap();
            kept_its_names(dir.path(), modified + Duration::from_millis(1))
        };
        assert!(kept_after(|folder| crate::create_folders(folder).unwrap()));
        assert!(!kept_after(|folder| fs::create_dir_all(folder).unwrap()));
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

    #[test]
    fn a_folder_that_we_made_right_before_the_look_explains_a_change() {
        let own = |top: &Path| crate::create_folders(&top.join("cache/own")).unwrap();
        let other = |top: &Path| fs::create_dir(top.join("other")).unwrap();
        for (is_ours, first, then) in [
            (
                true,
                &own as &dyn Fn(&Path),
                &(|_: &Path| {}) as &dyn Fn(&Path),
            ),
            (false, &other, &|_| {}),
            (false, &other, &own),
        ] {
            let dir = tempfile::tempdir().unwrap();
            later();
            first(dir.path());
            let changed = fs::metadata(dir.path()).unwrap().modified().unwrap();
            then(dir.path());
            let looked = changed + Duration::from_millis(5);
            assert_eq!(kept_its_names(dir.path(), looked), is_ours);
        }
    }

    #[test]
    fn a_file_that_we_took_away_explains_a_change() {
        crate::note_own_changes();
        let taken = |top: &Path| {
            let lock = top.join("lock");
            fs::write(&lock, "").unwrap();
            later();
            let taken = super::take_away(&lock, || fs::remove_file(&lock).unwrap());
            crate::note_taken(&lock, taken.unwrap());
        };
        assert!(kept(taken));
        assert!(!kept(|top| {
            taken(top);
            later();
            come_and_go(top);
        }));
        assert!(super::take_away(Path::new("no/such/file"), || {}).is_none());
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
