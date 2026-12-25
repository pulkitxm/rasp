use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::WalkEntry;

static ENTERED: Mutex<Option<BTreeSet<PathBuf>>> = Mutex::new(None);

pub(crate) fn note_entered() {
    _ = ENTERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default();
}

pub(super) fn enter(start: &Path, found: &[WalkEntry]) {
    let mut entered = ENTERED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entered) = &mut *entered {
        let folders = found.iter().filter(|entry| entry.is_dir);
        entered.extend(folders.map(|entry| entry.path.clone()));
        _ = entered.insert(start.to_path_buf());
    }
}

pub(crate) fn entered() -> BTreeSet<PathBuf> {
    let mut entered = ENTERED.lock().unwrap_or_else(PoisonError::into_inner);
    entered.take().unwrap_or_default()
}
