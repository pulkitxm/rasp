use std::collections::HashSet;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

pub const READS_FILE: &str = "RASP_READS_FILE";

struct Ledger {
    file: File,
    known: Mutex<HashSet<PathBuf>>,
}

static LEDGER: OnceLock<Option<Ledger>> = OnceLock::new();

fn ledger() -> Option<&'static Ledger> {
    let open = || {
        let name = std::env::var_os(READS_FILE)?;
        let open = || File::options().append(true).open(&name);
        Some(Ledger {
            file: crate::once_a_file_is_free(open).ok()?,
            known: Mutex::default(),
        })
    };
    LEDGER.get_or_init(open).as_ref()
}

pub fn notes_reads() -> bool {
    ledger().is_some()
}

pub(crate) fn note(path: &Path) {
    let Some(ledger) = ledger() else {
        return;
    };
    let Ok(path) = std::path::absolute(path) else {
        return;
    };
    let Some(mut line) = path.to_str().map(|text| text.as_bytes().to_vec()) else {
        return;
    };
    let mut known = ledger.known.lock().unwrap_or_else(PoisonError::into_inner);
    if known.insert(path) {
        line.push(0);
        drop((&ledger.file).write_all(&line));
    }
}

pub fn reads_in(file: &Path) -> Vec<PathBuf> {
    let noted = std::fs::read(file).unwrap_or_default();
    let mut paths: Vec<PathBuf> = noted
        .split(|byte| *byte == 0)
        .filter_map(|path| std::str::from_utf8(path).ok())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}
