use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Edit {
    before: Vec<u8>,
    after: Vec<u8>,
}

type Edits = BTreeMap<PathBuf, Edit>;

static EDITS: Mutex<Edits> = Mutex::new(Edits::new());

static CREATED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn created() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    CREATED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn remove_on_stop(path: &Path) {
    _ = created().insert(path.to_path_buf());
}

pub(crate) fn keep_on_stop(path: &Path) {
    _ = created().remove(path);
}

fn edits() -> MutexGuard<'static, Edits> {
    EDITS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn add(path: &Path, before: impl AsRef<[u8]>, after: impl AsRef<[u8]>) {
    let edit = Edit {
        before: before.as_ref().to_vec(),
        after: after.as_ref().to_vec(),
    };
    drop(edits().insert(path.to_path_buf(), edit));
}

pub(crate) fn settle(path: &Path) {
    drop(edits().remove(path));
}

pub(crate) struct Stopped {
    _edits: MutexGuard<'static, Edits>,
    _writes: rasp_write::Blocked,
}

pub(crate) fn stop_and_take_back() -> Stopped {
    let edits = edits();
    let writes = rasp_write::wait_and_block();
    for (path, edit) in edits.iter() {
        if std::fs::read(path).is_ok_and(|now| now == edit.after) {
            drop(writes.replace(path, &edit.before));
        }
    }
    for path in &*created() {
        drop(std::fs::remove_file(path));
    }
    Stopped {
        _edits: edits,
        _writes: writes,
    }
}

#[cfg(test)]
mod tests {
    use super::{add, keep_on_stop, remove_on_stop, settle, stop_and_take_back};

    #[test]
    fn only_an_edit_that_is_still_in_place_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("in place", "after", "before"),
            ("saved since", "mine", "mine"),
            ("not written yet", "before", "before"),
            ("verified", "after", "after"),
        ];
        for (name, now, _) in files {
            let path = dir.path().join(name);
            std::fs::write(&path, now).unwrap();
            add(&path, "before", "after");
        }
        settle(&dir.path().join("verified"));
        let [created, kept] = ["Cargo.lock", "kept.lock"].map(|name| dir.path().join(name));
        for path in [&created, &kept] {
            std::fs::write(path, "").unwrap();
            remove_on_stop(path);
        }
        keep_on_stop(&kept);
        drop(stop_and_take_back());
        assert!(!created.exists());
        assert!(kept.exists());
        keep_on_stop(&created);
        for (name, _, wanted) in files {
            let path = dir.path().join(name);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), wanted, "{name}");
            settle(&path);
        }
    }
}
