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
    std::mem::take(&mut *left())
}

pub(crate) fn name(staged: &Path, read: Option<&[u8]>, contents: &[u8]) -> PathBuf {
    let mut name = staged.file_stem().unwrap_or_default().to_owned();
    let read = read.map_or_else(|| ANY.to_owned(), signature);
    name.push(format!("-{read}-{}.old", signature(contents)));
    staged.with_file_name(name)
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

pub(crate) fn settle(path: &Path) -> bool {
    if is_known(path) {
        match std::fs::remove_file(path) {
            Ok(()) => return true,
            Err(error) => return error.kind() == ErrorKind::NotFound,
        }
    }
    if std::fs::symlink_metadata(path).is_err() {
        return true;
    }
    _ = left().insert(path.to_path_buf());
    false
}

#[cfg(unix)]
pub(crate) fn forget(path: &Path) {
    use std::os::unix::fs::MetadataExt as _;
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs().cast_signed());
    let is_abandoned = std::fs::symlink_metadata(path)
        .is_ok_and(|found| now - found.ctime() > crate::FORGOTTEN.as_secs().cast_signed());
    if is_abandoned {
        _ = settle(path);
    }
}

#[cfg(not(unix))]
pub(crate) const fn forget(_: &Path) {}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{is_leftover, left_texts, name, settle};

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
        assert!(left_texts().contains(&old));
        let any = name(&staged, None, b"written");
        fs::write(&any, "an old report").unwrap();
        assert!(settle(&any));
        let unmarked = folder.path().join(".rasp-aB3xY9.old");
        fs::write(&unmarked, "read").unwrap();
        assert!(!settle(&unmarked));
        assert!(left_texts().contains(&unmarked));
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
