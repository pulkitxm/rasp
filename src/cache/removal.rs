use std::fs::{DirEntry, File, TryLockError};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;

pub(crate) const PATIENTLY: usize = 200;
pub(crate) const ONCE: usize = 1;
const WINDOWS_SHARING_VIOLATION: i32 = 32;
const WINDOWS_DELETE_PENDING: i32 = 303;
const PAUSE: Duration = Duration::from_millis(5);
const ASIDE: &str = ".rasp-removed-";
const HELD: &str = "held";

struct Aside {
    path: PathBuf,
    held: Option<File>,
}

impl Aside {
    fn beside(path: &Path) -> Option<Self> {
        let path = tempfile::Builder::new()
            .prefix(ASIDE)
            .tempdir_in(path.parent()?)
            .ok()?
            .keep();
        let held = File::create_new(path.join(HELD))
            .ok()
            .filter(|held| held.try_lock().is_ok());
        Some(Self { path, held })
    }

    fn remove(self, attempts: usize) -> Result<()> {
        drop(self.held);
        until_gone(&self.path, attempts, |path| std::fs::remove_dir_all(path))
    }

    fn put_back(self, moved: &Path, folder: &Path) {
        drop(std::fs::rename(moved, folder));
        drop(self.held);
        drop(std::fs::remove_file(self.path.join(HELD)));
        drop(std::fs::remove_dir(&self.path));
    }
}

pub(crate) fn folder(folder: &Path, attempts: usize) -> Result<()> {
    for _ in 0..attempts {
        let Some(aside) = Aside::beside(folder) else {
            break;
        };
        let moved = aside.path.join("folder");
        match std::fs::rename(folder, &moved) {
            Ok(()) => {
                let removed = until_gone(&moved, attempts, |moved| std::fs::remove_dir_all(moved));
                if removed.is_err() {
                    aside.put_back(&moved, folder);
                    return removed;
                }
                return aside.remove(attempts);
            }
            Err(_) if is_gone(folder) => return aside.remove(attempts),
            Err(error) => {
                aside.remove(attempts)?;
                if !may_pass_soon(&error) {
                    break;
                }
                std::thread::sleep(PAUSE);
            }
        }
    }
    until_gone(folder, attempts, |folder| std::fs::remove_dir_all(folder))
}

pub(crate) fn file(file: &Path) -> Result<()> {
    until_gone(file, PATIENTLY, |file| std::fs::remove_file(file))
}

pub(crate) fn is_aside(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(ASIDE.as_bytes()))
}

pub(crate) fn is_a_folder(entry: &DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_dir()) || entry.path().is_dir()
}

pub(crate) fn finish(cache: &Path, attempts: usize) -> anyhow::Result<()> {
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
        .filter(|path| is_aside(path) && !is_held(path))
        .collect();
    let mut finished = Ok(());
    for path in left {
        let removed = until_gone(&path, attempts, |path| std::fs::remove_dir_all(path))
            .with_context(|| format!("cannot remove {}", path.display()));
        finished = finished.and(removed);
    }
    finished
}

fn is_held(aside: &Path) -> bool {
    File::open(aside.join(HELD))
        .is_ok_and(|held| matches!(held.try_lock(), Err(TryLockError::WouldBlock)))
}

fn until_gone(path: &Path, attempts: usize, remove: impl Fn(&Path) -> Result<()>) -> Result<()> {
    let mut left = attempts;
    loop {
        left = left.saturating_sub(1);
        match remove(path) {
            Err(_) if is_gone(path) => return Ok(()),
            Err(error) if left > 0 && may_pass_soon(&error) => std::thread::sleep(PAUSE),
            result => return result,
        }
    }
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
    use super::{ASIDE, ONCE, PATIENTLY, file, finish, folder, until_gone};

    #[test]
    fn what_others_removed_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        folder(&missing, PATIENTLY).unwrap();
        file(&missing).unwrap();
        until_gone(&missing, ONCE, |path| std::fs::remove_dir_all(path)).unwrap();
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
        finish(cache.path(), PATIENTLY).unwrap();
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
        finish(cache.path(), PATIENTLY).unwrap();
        assert!(aside.path.join("folder").exists());
        let path = aside.path.clone();
        drop(aside);
        finish(cache.path(), PATIENTLY).unwrap();
        assert!(!path.exists());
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
                finish(cache.path(), PATIENTLY).unwrap();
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
            assert_eq!(error, format!("cannot remove {}", left.display()));
            assert!(locked.join("leaf").exists());
            assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 1);
        }
        allow(0o700);
        finish(cache.path(), PATIENTLY).unwrap();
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
            while !looking.is_finished() {
                let tree = cache.path().join("tree");
                for at in 0..20 {
                    std::fs::create_dir_all(tree.join(at.to_string())).unwrap();
                }
                folder(&tree, PATIENTLY).unwrap();
            }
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
            let first = std::cell::Cell::new(true);
            until_gone(dir.path(), PATIENTLY, |path| {
                if first.replace(false) {
                    return Err(std::io::Error::from_raw_os_error(code));
                }
                std::fs::remove_dir_all(path)
            })
            .unwrap();
            assert!(!dir.path().exists(), "{code}");
        }
    }
}
