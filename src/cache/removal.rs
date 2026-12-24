use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;

const ATTEMPTS: usize = 200;
const PAUSE: Duration = Duration::from_millis(5);
const ASIDE: &str = ".removed-";

pub(crate) fn folder(folder: &Path) -> Result<()> {
    for _ in 1..ATTEMPTS {
        let Some(aside) = aside_of(folder) else {
            break;
        };
        let moved = aside.path().join("folder");
        match std::fs::rename(folder, &moved) {
            Ok(()) => {
                return until_gone(&moved, |moved| std::fs::remove_dir_all(moved))
                    .inspect_err(|_| drop(std::fs::rename(&moved, folder)));
            }
            Err(_) if is_gone(folder) => return Ok(()),
            Err(error) if removed_by_others_too(error.kind()) => std::thread::sleep(PAUSE),
            Err(_) => break,
        }
    }
    until_gone(folder, |folder| std::fs::remove_dir_all(folder))
}

pub(crate) fn file(file: &Path) -> Result<()> {
    until_gone(file, |file| std::fs::remove_file(file))
}

pub(crate) fn is_aside(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(ASIDE.as_bytes()))
}

pub(crate) fn finish(cache: &Path) {
    let folders = [
        cache.to_path_buf(),
        cache.join(super::RESULTS),
        cache.join(super::CARGO_TARGET),
        cache.join(super::RUFF_CACHE),
    ];
    let left: Vec<PathBuf> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|path| is_aside(path))
        .collect();
    for path in left {
        if let Some(aside) = aside_of(&path) {
            let moved = aside.path().join("folder");
            if std::fs::rename(path, &moved).is_ok() {
                drop(until_gone(&moved, |moved| std::fs::remove_dir_all(moved)));
            }
        }
    }
}

fn aside_of(path: &Path) -> Option<TempDir> {
    tempfile::Builder::new()
        .prefix(ASIDE)
        .tempdir_in(path.parent()?)
        .ok()
}

fn until_gone(path: &Path, remove: impl Fn(&Path) -> Result<()>) -> Result<()> {
    for _ in 1..ATTEMPTS {
        match remove(path) {
            Err(_) if is_gone(path) => return Ok(()),
            Err(error) if removed_by_others_too(error.kind()) => std::thread::sleep(PAUSE),
            result => return result,
        }
    }
    remove(path)
}

fn is_gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

const fn removed_by_others_too(error: ErrorKind) -> bool {
    match error {
        ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty => true,
        ErrorKind::PermissionDenied => cfg!(windows),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{ASIDE, file, finish, folder};

    #[test]
    fn what_others_removed_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        folder(&missing).unwrap();
        file(&missing).unwrap();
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
                let removing: Vec<_> = (0..8).map(|_| scope.spawn(|| folder(&tree))).collect();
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
        finish(cache.path());
        for left in &left {
            assert!(!left.exists(), "{}", left.display());
        }
        assert!(other.exists());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 3);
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
                            folder(&tree).unwrap();
                            assert!(!tree.exists());
                        }
                    })
                })
                .collect();
            while removing.iter().any(|removing| !removing.is_finished()) {
                finish(cache.path());
            }
        });
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_cannot_be_removed_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("entry");
        std::fs::write(&entry, "stored").unwrap();
        assert!(folder(&entry).is_err());
        assert!(entry.exists());
        assert!(file(dir.path()).is_err());
        assert!(entry.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
