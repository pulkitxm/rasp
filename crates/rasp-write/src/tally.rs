use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

static FIXED: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

pub fn note_fixed(path: &Path, problems: usize) {
    let mut fixed = FIXED.lock().unwrap_or_else(PoisonError::into_inner);
    *fixed.entry(path.to_path_buf()).or_default() += problems.max(1);
}

pub fn take_fixed() -> BTreeMap<PathBuf, usize> {
    std::mem::take(&mut *FIXED.lock().unwrap_or_else(PoisonError::into_inner))
}
