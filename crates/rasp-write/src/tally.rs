use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::platform::{Identity, Seen};

static FIXED: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

pub fn note_fixed(path: &Path, problems: usize) {
    let mut fixed = FIXED.lock().unwrap_or_else(PoisonError::into_inner);
    *fixed.entry(path.to_path_buf()).or_default() += problems.max(1);
}

pub fn take_fixed() -> BTreeMap<PathBuf, usize> {
    let noted = std::mem::take(&mut *FIXED.lock().unwrap_or_else(PoisonError::into_inner));
    let mut fixed = BTreeMap::new();
    let mut files: BTreeMap<Identity, (PathBuf, usize)> = BTreeMap::new();
    for (path, problems) in noted {
        if let Ok(seen) = Seen::behind(&path) {
            let (_, most) = files.entry(seen.identity()).or_insert((path, 0));
            *most = problems.max(*most);
        } else {
            _ = fixed.insert(path, problems);
        }
    }
    fixed.extend(files.into_values());
    fixed
}
