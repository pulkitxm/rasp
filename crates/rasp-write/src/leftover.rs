use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::PREFIX;
use crate::turns::mark;

const ANY: &str = "any";

static LEFT: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn left() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn left_texts() -> BTreeSet<PathBuf> {
    let mut texts = std::mem::take(&mut *left());
    texts.retain(|text| std::fs::symlink_metadata(text).is_ok());
    texts
}

pub(crate) fn name(staged: &Path, read: Option<&[u8]>, contents: &[u8]) -> PathBuf {
    let mut name = staged.file_stem().unwrap_or_default().to_owned();
    let read = read.map_or_else(|| ANY.to_owned(), signature);
    name.push(format!("-{read}-{}.old", signature(contents)));
    staged.with_file_name(name)
}

pub(crate) fn copy_ending(target: &Path) -> String {
    const LONGEST: usize = 40;
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let name: String = name.chars().take(LONGEST).collect();
    format!("-copy_of_{}.old", name.replace('-', "_"))
}

fn signature(text: &[u8]) -> String {
    format!("{:016x}", mark(text))
}

fn parts(name: &str) -> Option<impl Iterator<Item = &str>> {
    let (name, end) = name.strip_prefix(PREFIX)?.rsplit_once('.')?;
    let mut parts = name.split('-');
    let is_ours = matches!(end, "old" | "new") && parts.next().is_some_and(crate::is_random);
    is_ours.then_some(parts)
}

pub(crate) fn is_leftover(name: &str) -> bool {
    parts(name).is_some()
}

fn is_known(path: &Path) -> bool {
    let Some(mut known) = path.file_name().and_then(|name| parts(name.to_str()?)) else {
        return false;
    };
    let is_file = std::fs::symlink_metadata(path).is_ok_and(|found| found.is_file());
    is_file
        && std::fs::read(path).is_ok_and(|text| {
            let now = signature(&text);
            known.any(|known| known == ANY || known == now)
        })
}

fn has_partner(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    let Some(run) = name.and_then(|name| name.get(..PREFIX.len() + crate::RANDOM)) else {
        return false;
    };
    std::fs::read_dir(crate::parent(path))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .any(|other| {
            other.starts_with(run) && Some(&*other) != name && crate::is_staged(other.as_ref())
        })
}

pub(crate) fn settle(path: &Path) -> bool {
    let is_draft = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(crate::is_draft);
    if !has_partner(path) && (is_draft || is_known(path)) {
        match std::fs::remove_file(path) {
            Ok(()) => return true,
            Err(error) => return error.kind() == ErrorKind::NotFound,
        }
    }
    if std::fs::symlink_metadata(path).is_err() {
        return true;
    }
    if !is_draft {
        name_later(path);
    }
    false
}

fn name_later(path: &Path) {
    _ = left().insert(crate::whole(path));
}

pub(crate) fn forget(path: &Path) {
    if is_abandoned(path) {
        _ = settle(path);
    } else if !is_known(path) || has_partner(path) {
        name_later(path);
    }
}

#[cfg(unix)]
fn is_abandoned(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs().cast_signed());
    std::fs::symlink_metadata(path)
        .is_ok_and(|found| now - found.ctime() > crate::FORGOTTEN.as_secs().cast_signed())
}

#[cfg(not(unix))]
const fn is_abandoned(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{is_leftover, left, name, settle};

    #[test]
    fn only_a_text_that_rasp_knows_is_removed() {
        let folder = tempfile::tempdir().unwrap();
        let staged = folder.path().join(".rasp-aB3xY9.tmp");
        let old = name(&staged, Some(b"read"), b"written");
        for (text, is_removed) in [("read", true), ("written", true), ("typed", false)] {
            fs::write(&old, text).unwrap();
            assert_eq!(settle(&old), is_removed, "{text}");
            assert_eq!(old.exists(), !is_removed, "{text}");
        }
        assert!(left().remove(&crate::whole(&old)));
        let any = name(&folder.path().join(".rasp-000001.tmp"), None, b"written");
        fs::write(&any, "an old report").unwrap();
        assert!(settle(&any));
        let unmarked = folder.path().join(".rasp-000002.old");
        fs::write(&unmarked, "read").unwrap();
        assert!(!settle(&unmarked));
        assert!(left().remove(&crate::whole(&unmarked)));
    }

    #[test]
    fn a_swap_that_ended_between_its_two_steps_keeps_both_texts() {
        let folder = tempfile::tempdir().unwrap();
        let staged = folder.path().join(".rasp-aB3xY9.tmp");
        let old = name(&staged, Some(b"read"), b"written");
        fs::write(&staged, "written").unwrap();
        fs::write(&old, "read").unwrap();
        for _ in 0..2 {
            for path in [&old, &staged] {
                assert!(!settle(path));
            }
            assert!(left().remove(&crate::whole(&old)));
        }
        super::forget(&old);
        assert!(left().remove(&crate::whole(&old)));
        fs::remove_file(&staged).unwrap();
        super::forget(&old);
        assert!(old.exists() && !left().remove(&crate::whole(&old)));
        assert!(settle(&old));
    }

    #[test]
    fn a_text_of_a_swap_that_ends_during_the_cleanup_stays() {
        let folder = tempfile::tempdir().unwrap();
        let staged = folder.path().join(".rasp-aB3xY9.tmp");
        let old = name(&staged, Some(b"read"), b"written");
        fs::write(&old, "read").unwrap();
        let has_ended = AtomicBool::new(false);
        std::thread::scope(|scope| {
            _ = scope.spawn(|| {
                while !has_ended.load(Ordering::Relaxed) {
                    drop(fs::write(&staged, "written"));
                    drop(fs::remove_file(&staged));
                }
            });
            (0..5000).for_each(|_| super::forget(&old));
            has_ended.store(true, Ordering::Relaxed);
        });
        _ = left().remove(&crate::whole(&old));
        assert!(old.exists());
    }

    #[test]
    fn a_text_of_the_user_beside_a_file_is_named_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let old = name(&folder.path().join(".rasp-aB3xY9.tmp"), Some(b"a"), b"b");
        fs::write(&old, "typed").unwrap();
        super::forget(&old);
        assert!(old.exists() && left().remove(&crate::whole(&old)));
    }

    #[test]
    fn a_name_of_the_user_is_no_leftover() {
        let old = name(Path::new(".rasp-aB3xY9.tmp"), Some(b"a"), b"b");
        assert!(is_leftover(old.to_str().unwrap()));
        for name in [".rasp-notes.old", ".rasp-.old", "a.old", ".rasp-aB3xY9.txt"] {
            assert!(!is_leftover(name), "{name}");
        }
    }
}
