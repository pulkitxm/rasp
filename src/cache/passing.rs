use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use rasp_write::Taken;
use serde::{Deserialize, Serialize};

pub(crate) const FILE: &str = "RASP_PASSING_FILE";

static EVERY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[derive(Serialize, Deserialize)]
struct Passing {
    path: PathBuf,
    from: SystemTime,
    to: SystemTime,
}

pub(crate) fn take_away(path: &Path, take: impl FnOnce()) {
    let Some(taken) = rasp_write::take_away(path, take) else {
        return;
    };
    rasp_write::note_taken(path, taken);
    let Taken { from, to } = taken;
    let path = real(path);
    if let Ok(line) = serde_json::to_string(&Passing { path, from, to }) {
        tell(&format!("{line}\n"));
    }
}

pub(crate) fn real(path: &Path) -> PathBuf {
    let folder = path.parent().map(std::fs::canonicalize);
    match (folder, path.file_name()) {
        (Some(Ok(folder)), Some(name)) => folder.join(name),
        _ => path.to_path_buf(),
    }
}

fn tell(lines: &str) {
    let Some(file) = std::env::var_os(FILE) else {
        return;
    };
    let open = || std::fs::File::options().append(true).open(&file);
    if let Ok(mut file) = rasp_write::once_a_file_is_free(open) {
        drop(file.write_all(lines.as_bytes()));
    }
}

pub(crate) fn told(file: &Path) -> Vec<PathBuf> {
    let lines = rasp_write::read_to_string(file).unwrap_or_default();
    if lines.is_empty() {
        return Vec::new();
    }
    tell(&lines);
    let told = lines
        .lines()
        .filter_map(|line| serde_json::from_str::<Passing>(line).ok());
    let paths: Vec<PathBuf> = told
        .map(|Passing { path, from, to }| {
            rasp_write::note_taken(&path, Taken { from, to });
            path
        })
        .collect();
    let mut every = EVERY.lock().unwrap_or_else(PoisonError::into_inner);
    every.extend(paths.iter().cloned());
    drop(every);
    paths
}

pub(crate) fn every() -> Vec<PathBuf> {
    let every = EVERY.lock().unwrap_or_else(PoisonError::into_inner);
    every.clone()
}
