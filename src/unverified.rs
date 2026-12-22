use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Edit {
    before: String,
    after: String,
}

type Edits = BTreeMap<PathBuf, Edit>;

static EDITS: Mutex<Edits> = Mutex::new(Edits::new());

fn edits() -> MutexGuard<'static, Edits> {
    EDITS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn add(path: &Path, before: &str, after: &str) {
    let edit = Edit {
        before: before.to_owned(),
        after: after.to_owned(),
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
        if std::fs::read(path).is_ok_and(|now| now == edit.after.as_bytes()) {
            drop(writes.replace(path, &edit.before));
        }
    }
    Stopped {
        _edits: edits,
        _writes: writes,
    }
}
