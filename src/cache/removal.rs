use std::io::{ErrorKind, Result};
use std::path::Path;
use std::time::Duration;

const ATTEMPTS: usize = 200;
const PAUSE: Duration = Duration::from_millis(5);

pub(crate) fn folder(folder: &Path) -> Result<()> {
    until_gone(folder, |folder| std::fs::remove_dir_all(folder))
}

pub(crate) fn file(file: &Path) -> Result<()> {
    until_gone(file, |file| std::fs::remove_file(file))
}

fn until_gone(path: &Path, remove: impl Fn(&Path) -> Result<()>) -> Result<()> {
    for _ in 1..ATTEMPTS {
        match remove(path) {
            Err(error) if is_gone(path) => {
                drop(error);
                return Ok(());
            }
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
    use super::{file, folder};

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
    fn what_cannot_be_removed_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("entry");
        std::fs::write(&entry, "stored").unwrap();
        assert!(folder(&entry).is_err());
        assert!(entry.exists());
        assert!(file(dir.path()).is_err());
        assert!(entry.exists());
    }
}
