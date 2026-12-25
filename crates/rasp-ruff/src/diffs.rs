use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

static DIFFS: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

pub(crate) fn keep(path: &Path, diff: String) {
    DIFFS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), diff);
}

pub(crate) fn print() -> io::Result<()> {
    let diffs = std::mem::take(&mut *DIFFS.lock().unwrap_or_else(PoisonError::into_inner));
    let mut stdout = io::stdout().lock();
    let written = diffs
        .values()
        .try_for_each(|diff| stdout.write_all(diff.as_bytes()));
    match written {
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}
