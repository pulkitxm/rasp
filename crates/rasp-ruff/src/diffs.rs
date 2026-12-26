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

const SHOWN: &str = "ruff diff";

pub(crate) fn print() -> io::Result<()> {
    let mut diffs = std::mem::take(&mut *DIFFS.lock().unwrap_or_else(PoisonError::into_inner));
    diffs.retain(|path, _| rasp_crash::kept(SHOWN, path).is_none());
    let mut stdout = rasp_write::stdout().lock();
    let written = diffs
        .values()
        .try_for_each(|diff| stdout.write_all(diff.as_bytes()))
        .and_then(|()| stdout.flush());
    match written {
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => {
            for path in diffs.keys() {
                rasp_crash::keep(SHOWN, path, String::new());
            }
            written
        }
    }
}
