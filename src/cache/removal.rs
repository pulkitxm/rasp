use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ATTEMPTS: usize = 200;
const PAUSE: Duration = Duration::from_millis(5);
const ASIDE: &str = ".removed-";

pub(crate) fn folder(folder: &Path) -> Result<()> {
    let Some(aside) = folder.parent().and_then(|parent| {
        tempfile::Builder::new()
            .prefix(ASIDE)
            .tempdir_in(parent)
            .ok()
    }) else {
        return until_gone(folder, |folder| std::fs::remove_dir_all(folder));
    };
    let moved = aside.path().join("folder");
    if until_gone(folder, |folder| std::fs::rename(folder, &moved)).is_err() {
        return until_gone(folder, |folder| std::fs::remove_dir_all(folder));
    }
    if is_gone(&moved) {
        return Ok(());
    }
    until_gone(&moved, |moved| std::fs::remove_dir_all(moved))
        .inspect_err(|_| drop(std::fs::rename(&moved, folder)))
}

pub(crate) fn file(file: &Path) -> Result<()> {
    until_gone(file, |file| std::fs::remove_file(file))
}

pub(crate) fn is_aside(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(ASIDE.as_bytes()))
}

pub(crate) fn finish(base: &Path) {
    finish_older_than(super::KEEP_UNFINISHED, base);
}

fn finish_older_than(age: Duration, base: &Path) {
    let aside: Vec<PathBuf> = std::fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_aside(path) && super::older_than(path, age))
        .collect();
    for path in aside {
        drop(std::fs::remove_dir_all(path));
    }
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
    use std::time::Duration;

    use super::{ASIDE, file, finish, finish_older_than, folder};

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
    fn what_a_stopped_removal_left_is_removed_an_hour_later() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join(format!("{ASIDE}left"));
        let other = dir.path().join("other");
        std::fs::create_dir_all(left.join("folder")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        finish(dir.path());
        assert!(left.exists());
        finish_older_than(Duration::ZERO, dir.path());
        assert!(!left.exists());
        assert!(other.exists());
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
