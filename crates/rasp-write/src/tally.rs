use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::platform::Seen;

static FIXED: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub files: usize,
    pub problems: usize,
}

pub fn note_fixed(path: &Path, problems: usize) {
    let mut fixed = FIXED.lock().unwrap_or_else(PoisonError::into_inner);
    *fixed.entry(path.to_path_buf()).or_default() += problems.max(1);
}

#[must_use]
pub fn fixed_so_far() -> BTreeMap<PathBuf, usize> {
    FIXED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn take_fixed() -> Tally {
    let fixed = std::mem::take(&mut *FIXED.lock().unwrap_or_else(PoisonError::into_inner));
    let files: BTreeSet<_> = fixed
        .keys()
        .map(|path| Seen::behind(path).map_or(Err(path), |seen| Ok(seen.identity())))
        .collect();
    Tally {
        files: files.len(),
        problems: fixed.values().sum(),
    }
}
