use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

use rayon::iter::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};
use rustc_hash::FxHashSet;

use crate::canonical::Canonical;

const MANY: usize = 128;
const TOGETHER: usize = 16;

#[derive(Debug)]
struct Seen {
    cwd: PathBuf,
    files: FxHashSet<OsString>,
}

static SEEN: RwLock<Option<Seen>> = RwLock::new(None);

pub(crate) struct Looked;

impl Drop for Looked {
    fn drop(&mut self) {
        forget();
    }
}

pub(crate) fn forget() {
    *SEEN.write().unwrap_or_else(PoisonError::into_inner) = None;
}

fn real_files(paths: &[PathBuf]) -> FxHashSet<OsString> {
    let mut canonical = Canonical::default();
    let is_file = |path: &PathBuf| path.symlink_metadata().is_ok_and(|found| found.is_file());
    let mut is_itself = |path: &PathBuf| {
        let real = canonical.entry(path);
        real.is_ok_and(|real| real.as_os_str() == path.as_os_str())
    };
    paths
        .iter()
        .zip(of_each(paths, is_file))
        .filter(|(path, is_file)| *is_file && is_itself(path))
        .map(|(path, _)| path.as_os_str().to_owned())
        .collect()
}

pub(crate) fn of_each<T: Sync>(items: &[T], holds: impl Fn(&T) -> bool + Sync) -> Vec<bool> {
    let together = || {
        items
            .par_iter()
            .with_min_len(TOGETHER)
            .map(&holds)
            .collect()
    };
    let spread = (items.len() >= MANY).then(|| crate::fmt::on_large_stacks(together).ok());
    spread
        .flatten()
        .unwrap_or_else(|| items.iter().map(holds).collect())
}

pub(crate) fn at(paths: &[PathBuf], cwd: &Path) -> Looked {
    let files = real_files(paths);
    *SEEN.write().unwrap_or_else(PoisonError::into_inner) = Some(Seen {
        cwd: cwd.to_path_buf(),
        files,
    });
    Looked
}

pub(crate) fn is_real_file(path: &Path) -> bool {
    let seen = SEEN.read().unwrap_or_else(PoisonError::into_inner);
    seen.as_ref()
        .is_some_and(|seen| seen.files.contains(path.as_os_str()))
}

fn was_seen(path: &Path) -> bool {
    if path.is_absolute() {
        return is_real_file(path);
    }
    let seen = SEEN.read().unwrap_or_else(PoisonError::into_inner);
    seen.as_ref()
        .is_some_and(|seen| seen.files.contains(seen.cwd.join(path).as_os_str()))
}

pub(crate) fn is_file(path: &Path) -> bool {
    was_seen(path) || path.is_file()
}

pub(crate) fn is_dir(path: &Path) -> bool {
    !was_seen(path) && path.is_dir()
}

pub(crate) fn exists(path: &Path) -> bool {
    was_seen(path) || path.exists()
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{at, exists, is_dir, is_file, is_real_file};
    use crate::canonical::Canonical;

    #[test]
    fn a_named_file_is_looked_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let (file, folder) = (root.join("a.py"), root.join("b"));
        std::fs::write(&file, "").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let missing = root.join("c.py");
        let looked = at(&[file.clone(), folder.clone(), missing.clone()], &root);
        assert!(!is_real_file(&folder) && is_dir(&folder));
        assert!(!is_real_file(&missing) && !exists(&missing));
        if cfg!(windows) {
            return;
        }
        std::fs::remove_file(&file).unwrap();
        assert!(is_real_file(&file) && is_file(&file) && exists(&file) && !is_dir(&file));
        assert!(is_file("a.py".as_ref()) && !is_real_file("a.py".as_ref()));
        assert_eq!(Canonical::default().path(&file).unwrap(), file);
        drop(looked);
        assert!(!is_real_file(&file) && !is_file(&file) && !exists("a.py".as_ref()));
    }

    #[test]
    fn many_named_files_are_asked_by_more_than_one_thread() {
        if crate::fmt::on_large_stacks(rayon::current_num_threads).unwrap() < 2 {
            return;
        }
        let items: Vec<usize> = (0..super::MANY).collect();
        let (first, has_second) = (OnceLock::new(), AtomicBool::new(false));
        let is_odd = |item: &usize| {
            let here = std::thread::current().id();
            if *first.get_or_init(|| here) == here {
                while !has_second.load(Ordering::Relaxed) {
                    std::thread::yield_now();
                }
            } else {
                has_second.store(true, Ordering::Relaxed);
            }
            item % 2 == 1
        };
        let expected: Vec<bool> = items.iter().map(|item| item % 2 == 1).collect();
        assert_eq!(super::of_each(&items, is_odd), expected);
        let here = std::thread::current().id();
        let few = super::of_each(&items[1..], |_| std::thread::current().id() == here);
        assert!(few.len() == items.len() - 1 && !few.contains(&false));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_and_a_file_below_a_link_are_no_real_files() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/a.py"), "").unwrap();
        symlink(root.join("real"), root.join("folder")).unwrap();
        symlink(root.join("real/a.py"), root.join("link.py")).unwrap();
        let named = [root.join("folder/a.py"), root.join("link.py")];
        assert!(super::real_files(&named).is_empty());
    }
}
