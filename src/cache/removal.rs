use std::fs::{DirEntry, File, TryLockError};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;

pub(crate) const PATIENTLY: usize = 200;
pub(crate) const ONCE: usize = 1;
const PAUSE: Duration = Duration::from_millis(5);
const LONG_PAUSE: Duration = Duration::from_millis(45);
const SHORT_PAUSES: usize = 100;
const WINDOWS_SHARING_VIOLATION: i32 = 32;
const WINDOWS_DELETE_PENDING: i32 = 303;
const ASIDE: &str = ".rasp-removed-";
const HELD: &str = "held";
const MOVED: &str = "folder";

enum Claim {
    Mine(File),
    NoLocks,
    Taken,
}

fn claim(aside: &Path, new: bool) -> Result<Claim> {
    let path = aside.join(HELD);
    if std::fs::symlink_metadata(&path).is_ok_and(|found| !found.is_file()) {
        return Ok(Claim::NoLocks);
    }
    let held = File::options()
        .write(true)
        .create(true)
        .create_new(new)
        .truncate(false)
        .open(&path);
    let held = match held {
        Ok(held) => held,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(Claim::Taken),
        Err(error) if may_pass_soon(&error) => return Err(error),
        Err(_) => return Ok(Claim::NoLocks),
    };
    Ok(match held.try_lock() {
        Ok(()) if is_gone(&path) => Claim::Taken,
        Ok(()) => Claim::Mine(held),
        Err(TryLockError::WouldBlock) => Claim::Taken,
        Err(TryLockError::Error(_)) => Claim::NoLocks,
    })
}

fn clear(aside: &Path, held: Option<File>) -> Result<()> {
    let moved = aside.join(MOVED);
    if std::fs::symlink_metadata(&moved).is_ok_and(|found| found.is_dir()) {
        std::fs::remove_dir_all(moved)?;
    }
    drop(std::fs::remove_file(aside.join(HELD)));
    drop(held);
    std::fs::remove_dir_all(aside)
}

struct Aside {
    path: PathBuf,
    held: Option<File>,
}

impl Aside {
    fn beside(path: &Path) -> Option<Self> {
        for _ in 0..PATIENTLY {
            let path = tempfile::Builder::new()
                .prefix(ASIDE)
                .tempdir_in(path.parent()?)
                .ok()?
                .keep();
            let held = match claim(&path, true) {
                Ok(Claim::Mine(held)) => Some(held),
                Ok(Claim::NoLocks) | Err(_) => None,
                Ok(Claim::Taken) => {
                    drop(std::fs::remove_dir_all(path));
                    continue;
                }
            };
            return Some(Self { path, held });
        }
        None
    }

    fn remove(self, attempts: usize) -> Result<()> {
        let Self { path, mut held } = self;
        until_gone(&path, attempts, |path| clear(path, held.take()))
            .map_err(|error| Error::new(error.kind(), cannot_remove(&path, &error)))
    }
}

pub(crate) fn folder(folder: &Path, attempts: usize) -> Result<()> {
    for _ in 0..attempts {
        let Some(aside) = Aside::beside(folder) else {
            break;
        };
        let moved = aside.path.join(MOVED);
        match std::fs::rename(folder, &moved) {
            Ok(()) => {
                let removed = until_gone(&moved, attempts, |moved| std::fs::remove_dir_all(moved));
                if removed.is_err() && std::fs::rename(&moved, folder).is_ok() {
                    drop(aside.remove(ONCE));
                    return removed;
                }
                return removed.and_then(|()| aside.remove(attempts));
            }
            Err(_) if is_gone(folder) => return aside.remove(attempts),
            Err(error) => {
                drop(aside.remove(attempts));
                if !may_pass_soon(&error) {
                    break;
                }
                std::thread::sleep(PAUSE);
            }
        }
    }
    until_gone(folder, attempts, |folder| std::fs::remove_dir_all(folder))
}

pub(crate) fn contents(folder: &Path, kept: impl Fn(&Path) -> bool) -> anyhow::Result<bool> {
    let listed = once_settled(|| std::fs::read_dir(folder)?.collect::<Result<Vec<_>>>());
    let entries = match listed {
        Err(error)
            if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
                || is_gone(folder)
                || folder.is_file() =>
        {
            return Ok(false);
        }
        entries => entries.with_context(|| format!("cannot read {}", folder.display()))?,
    };
    let mut removed = false;
    let mut stuck = Vec::new();
    for entry in entries {
        let path = entry.path();
        let is_a_folder = is_a_folder(&entry);
        if (is_aside(&path) && is_a_folder) || kept(&path) {
            continue;
        }
        let gone = if is_a_folder {
            self::folder(&path, PATIENTLY)
        } else {
            file(&path)
        };
        match gone {
            Ok(()) => removed = true,
            Err(error) => stuck.push(cannot_remove(&path, &error)),
        }
    }
    anyhow::ensure!(stuck.is_empty(), stuck.join("\n"));
    drop(std::fs::remove_dir(folder));
    Ok(removed)
}

fn cannot_remove(path: &Path, error: &Error) -> String {
    format!("cannot remove {}: {error}", path.display())
}

pub(crate) fn file(file: &Path) -> Result<()> {
    until_gone(file, PATIENTLY, |file| std::fs::remove_file(file))
}

pub(crate) fn is_aside(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(ASIDE.as_bytes()))
}

fn is_a_folder(entry: &DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_dir()) || entry.path().is_dir()
}

pub(crate) fn finish(cache: &Path, attempts: usize) -> anyhow::Result<bool> {
    let folders = [
        cache.to_path_buf(),
        cache.join(super::RESULTS),
        cache.join(super::CARGO_TARGET),
        cache.join(super::RUFF_CACHE),
    ];
    let left: Vec<PathBuf> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(Iterator::flatten)
        .filter(is_a_folder)
        .map(|entry| entry.path())
        .filter(|path| is_aside(path))
        .collect();
    let mut finished = false;
    let mut stuck = Vec::new();
    for path in left {
        let removed = until_gone(&path, attempts, |aside| finish_one(aside, &mut finished));
        if let Err(error) = removed {
            stuck.push(cannot_remove(&path, &error));
        }
    }
    anyhow::ensure!(stuck.is_empty(), stuck.join("\n"));
    Ok(finished)
}

fn finish_one(aside: &Path, finished: &mut bool) -> Result<()> {
    if !std::fs::symlink_metadata(aside)?.is_dir() {
        return std::fs::remove_dir_all(aside);
    }
    let held = match claim(aside, false)? {
        Claim::Mine(held) => Some(held),
        Claim::NoLocks => None,
        Claim::Taken => return Ok(()),
    };
    *finished |= !is_gone(&aside.join(MOVED));
    clear(aside, held)
}

const fn pause(tried: usize) -> Duration {
    if tried <= SHORT_PAUSES {
        PAUSE
    } else {
        LONG_PAUSE
    }
}

fn until_gone(
    path: &Path,
    attempts: usize,
    mut remove: impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    let mut tried = 0;
    loop {
        tried += 1;
        match remove(path) {
            Err(_) if is_gone(path) => return Ok(()),
            Err(error) if tried < attempts && may_pass_soon(&error) => {
                std::thread::sleep(pause(tried));
            }
            result => return result,
        }
    }
}

pub(crate) fn once_settled<T>(look: impl Fn() -> Result<T>) -> Result<T> {
    for tried in ONCE..PATIENTLY {
        match look() {
            Err(error) if error.kind() != ErrorKind::NotFound && may_pass_soon(&error) => {
                std::thread::sleep(pause(tried));
            }
            seen => return seen,
        }
    }
    look()
}

fn is_gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn may_pass_soon(error: &Error) -> bool {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty => true,
        ErrorKind::PermissionDenied => cfg!(windows),
        _ => {
            cfg!(windows)
                && matches!(
                    error.raw_os_error(),
                    Some(WINDOWS_SHARING_VIOLATION | WINDOWS_DELETE_PENDING)
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{Error, ErrorKind};

    use super::{ASIDE, ONCE, PATIENTLY, contents, file, finish, folder, once_settled, until_gone};

    #[test]
    fn a_look_waits_for_a_removal_that_is_under_way() {
        let looks = |errors: usize, kind: ErrorKind| {
            let looks = Cell::new(0);
            let seen = once_settled(|| {
                looks.set(looks.get() + 1);
                if looks.get() > errors {
                    Ok(())
                } else {
                    Err(Error::from(kind))
                }
            });
            (looks.get(), seen.is_ok())
        };
        let waits = if cfg!(windows) { (4, true) } else { (1, false) };
        assert_eq!(looks(3, ErrorKind::PermissionDenied), waits);
        assert_eq!(looks(3, ErrorKind::DirectoryNotEmpty), (4, true));
        assert_eq!(looks(3, ErrorKind::NotFound), (1, false));
        assert_eq!(
            looks(PATIENTLY, ErrorKind::DirectoryNotEmpty),
            (PATIENTLY, false)
        );
    }

    #[test]
    fn what_others_removed_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        folder(&missing, PATIENTLY).unwrap();
        file(&missing).unwrap();
        until_gone(&missing, ONCE, |path| std::fs::remove_dir_all(path)).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn what_another_process_still_uses_is_waited_for() {
        const ACCESS_DENIED: i32 = 5;
        for code in [
            ACCESS_DENIED,
            super::WINDOWS_SHARING_VIOLATION,
            super::WINDOWS_DELETE_PENDING,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let first = Cell::new(true);
            until_gone(dir.path(), PATIENTLY, |path| {
                if first.replace(false) {
                    return Err(Error::from_raw_os_error(code));
                }
                std::fs::remove_dir_all(path)
            })
            .unwrap();
            assert!(!dir.path().exists(), "{code}");
        }
    }

    #[test]
    fn one_tree_is_removed_by_many_at_once() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let tree = dir.path().join("tree");
            for at in 0..40 {
                let branch = tree.join(at.to_string()).join("deep");
                std::fs::create_dir_all(&branch).unwrap();
                std::fs::write(branch.join("leaf"), "stored").unwrap();
            }
            std::thread::scope(|scope| {
                let removing: Vec<_> = (0..8)
                    .map(|_| scope.spawn(|| folder(&tree, PATIENTLY)))
                    .collect();
                for removed in removing {
                    removed.join().unwrap().unwrap();
                }
            });
            assert!(!tree.exists());
        }
    }

    #[test]
    fn what_a_stopped_removal_left_is_removed_by_the_next() {
        let cache = tempfile::tempdir().unwrap();
        let left = ["", "results", "cargo-target", "ruff"]
            .map(|base| cache.path().join(base).join(format!("{ASIDE}left")));
        for left in &left {
            std::fs::create_dir_all(left.join("folder/deep")).unwrap();
        }
        let other = cache.path().join("ruff/other");
        std::fs::create_dir_all(&other).unwrap();
        assert!(finish(cache.path(), PATIENTLY).unwrap());
        for left in &left {
            assert!(!left.exists(), "{}", left.display());
        }
        assert!(other.exists());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 3);
    }

    #[test]
    fn what_a_running_removal_holds_is_left_to_it() {
        let cache = tempfile::tempdir().unwrap();
        let aside = super::Aside::beside(&cache.path().join("tree")).unwrap();
        std::fs::create_dir_all(aside.path.join("folder")).unwrap();
        assert!(!finish(cache.path(), PATIENTLY).unwrap());
        assert!(aside.path.join("folder").exists());
        let path = aside.path.clone();
        let held = aside.held.unwrap();
        drop(held.unlock());
        drop(held);
        assert!(finish(cache.path(), PATIENTLY).unwrap());
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_named_like_what_was_left_loses_nothing_behind_it() {
        let cache = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let precious = outside.path().join("folder/precious");
        std::fs::create_dir_all(precious.parent().unwrap()).unwrap();
        std::fs::write(&precious, "kept").unwrap();
        let link = cache.path().join(format!("{ASIDE}link"));
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        assert!(!finish(cache.path(), PATIENTLY).unwrap());
        assert!(precious.exists());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_was_left_is_removed_with_all_that_is_in_it() {
        let cache = tempfile::tempdir().unwrap();
        let left = cache.path().join(format!("{ASIDE}left"));
        std::fs::create_dir_all(left.join("held")).unwrap();
        std::fs::create_dir_all(left.join("folder")).unwrap();
        std::fs::write(left.join(".DS_Store"), "").unwrap();
        assert!(finish(cache.path(), PATIENTLY).unwrap());
        assert!(!left.exists());
        std::fs::create_dir_all(&left).unwrap();
        std::fs::write(left.join("folder"), "").unwrap();
        assert!(finish(cache.path(), PATIENTLY).unwrap());
        assert!(!left.exists());
    }

    #[test]
    fn a_cache_that_is_no_folder_holds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        for nothing in [&file, &file.join("below"), &dir.path().join("missing")] {
            assert!(!contents(nothing, |_| false).unwrap());
        }
        assert!(file.exists());
        #[cfg(unix)]
        {
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(dir.path().join("gone"), &link).unwrap();
            assert!(!contents(&link, |_| false).unwrap());
        }
    }

    #[test]
    fn a_folder_is_removed_although_others_finish_what_was_left() {
        let cache = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            let removing: Vec<_> = (0..4)
                .map(|at| {
                    let tree = cache.path().join(at.to_string());
                    scope.spawn(move || {
                        for _ in 0..50 {
                            std::fs::create_dir_all(tree.join("deep")).unwrap();
                            folder(&tree, PATIENTLY).unwrap();
                            assert!(!tree.exists());
                        }
                    })
                })
                .collect();
            while removing.iter().any(|removing| !removing.is_finished()) {
                _ = finish(cache.path(), PATIENTLY).unwrap();
            }
        });
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_cannot_be_removed_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("entry");
        std::fs::write(&entry, "stored").unwrap();
        assert!(folder(&entry, PATIENTLY).is_err());
        assert!(entry.exists());
        assert!(file(dir.path()).is_err());
        assert!(entry.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn what_another_process_still_holds_is_removed_once_it_lets_go() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("entry");
        std::fs::write(&entry, "stored").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&entry)
            .unwrap();
        assert_eq!(
            std::fs::remove_file(&entry).unwrap_err().raw_os_error(),
            Some(super::WINDOWS_SHARING_VIOLATION)
        );
        std::thread::scope(|scope| {
            drop(scope.spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                drop(held);
            }));
            file(&entry).unwrap();
        });
        assert!(!entry.exists());
    }

    #[cfg(unix)]
    #[test]
    fn what_was_left_and_cannot_be_removed_stays_where_it_is_and_is_reported() {
        use std::os::unix::fs::PermissionsExt as _;

        let cache = tempfile::tempdir().unwrap();
        let left = cache.path().join(format!("{ASIDE}left"));
        let locked = left.join("folder/locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("leaf"), "stored").unwrap();
        let allow = |mode| {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        allow(0o500);
        if std::fs::write(locked.join("probe"), "").is_ok() {
            return;
        }
        for _ in 0..3 {
            let error = finish(cache.path(), PATIENTLY).unwrap_err().to_string();
            assert!(
                error.starts_with(&format!("cannot remove {}: ", left.display())),
                "{error}"
            );
            assert!(locked.join("leaf").exists());
            assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 1);
        }
        allow(0o700);
        assert!(finish(cache.path(), PATIENTLY).unwrap());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn what_another_process_uses_is_removed_once_it_lets_go() {
        use std::cell::{Cell, RefCell};
        use std::os::windows::fs::OpenOptionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let used = dir.path().join("used");
        std::fs::create_dir(&used).unwrap();
        std::fs::write(used.join("leaf"), "stored").unwrap();
        let mut alone = std::fs::OpenOptions::new();
        let reader = alone.read(true).share_mode(0).open(used.join("leaf"));
        let reader = RefCell::new(Some(reader.unwrap()));
        let attempts = Cell::new(0);
        until_gone(&used, PATIENTLY, |used| {
            attempts.set(attempts.get() + 1);
            if attempts.get() == 3 {
                drop(reader.take());
            }
            std::fs::remove_dir_all(used)
        })
        .unwrap();
        assert!(attempts.get() >= 3, "{} attempts", attempts.get());
        assert!(!used.exists());
    }

    #[cfg(windows)]
    #[test]
    fn nothing_is_left_although_another_process_looks_at_what_is_moved_aside() {
        use std::os::windows::fs::OpenOptionsExt as _;
        use std::sync::atomic::{AtomicUsize, Ordering};

        const READ_AND_WRITE: u32 = 3;
        const FOLDERS_TOO: u32 = 0x0200_0000;
        const LOOKS: usize = 5;

        struct Stop<'a>(&'a AtomicUsize);

        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(LOOKS, Ordering::Relaxed);
            }
        }

        let cache = tempfile::tempdir().unwrap();
        let looks = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let looking = scope.spawn(|| {
                while looks.load(Ordering::Relaxed) < LOOKS {
                    for entry in std::fs::read_dir(cache.path()).unwrap().flatten() {
                        if !super::is_aside(&entry.path()) {
                            continue;
                        }
                        let looked = std::fs::OpenOptions::new()
                            .read(true)
                            .share_mode(READ_AND_WRITE)
                            .custom_flags(FOLDERS_TOO)
                            .open(entry.path());
                        if looked.is_ok() {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            _ = looks.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            });
            let stop = Stop(&looks);
            while !looking.is_finished() {
                let tree = cache.path().join("tree");
                for at in 0..20 {
                    std::fs::create_dir_all(tree.join(at.to_string())).unwrap();
                }
                folder(&tree, PATIENTLY).unwrap();
            }
            drop(stop);
        });
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn what_another_process_still_deletes_is_waited_for() {
        const ACCESS_DENIED: i32 = 5;
        const DIRECTORY_NOT_EMPTY: i32 = 145;
        for code in [
            ACCESS_DENIED,
            super::WINDOWS_SHARING_VIOLATION,
            DIRECTORY_NOT_EMPTY,
            super::WINDOWS_DELETE_PENDING,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let first = Cell::new(true);
            until_gone(dir.path(), PATIENTLY, |path| {
                if first.replace(false) {
                    return Err(Error::from_raw_os_error(code));
                }
                std::fs::remove_dir_all(path)
            })
            .unwrap();
            assert!(!dir.path().exists(), "{code}");
        }
    }
}
