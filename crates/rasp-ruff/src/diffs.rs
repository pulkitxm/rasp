use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const SHOWN: &str = "ruff diff";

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
    let written: io::Result<()> = diffs
        .iter()
        .filter(|(path, _)| rasp_crash::kept(SHOWN, path).is_none())
        .try_for_each(|(path, diff)| {
            stdout.write_all(diff.as_bytes())?;
            stdout.flush()?;
            rasp_crash::keep(SHOWN, path, String::new());
            Ok(())
        });
    match written {
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}
