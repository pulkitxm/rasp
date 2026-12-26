use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

const MOST_THREADS: usize = 4;

static LAST: Mutex<Option<(Instant, Arc<OpenFiles>)>> = Mutex::new(None);

#[derive(Debug, Default)]
pub(super) struct OpenFiles(HashMap<PathBuf, Vec<PathBuf>>);

fn is_a_number(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().iter().all(u8::is_ascii_digit))
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = rasp_write::list(folder).unwrap_or_default();
    entries
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| is_a_number(path))
        .collect()
}

fn has_lost_its_name(target: &Path) -> bool {
    target
        .as_os_str()
        .as_encoded_bytes()
        .ends_with(b" (deleted)")
}

fn handles_of(processes: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    processes
        .iter()
        .flat_map(|process| entries(&process.join("fd")))
        .filter_map(|handle| Some((std::fs::read_link(&handle).ok()?, handle)))
        .filter(|(target, _)| {
            target.is_absolute() && (!target.starts_with("/dev") || target.starts_with("/dev/shm"))
        })
        .collect()
}

fn writes(handle: &Path) -> bool {
    let info = handle
        .file_name()
        .and_then(|name| Some(handle.parent()?.with_file_name("fdinfo").join(name)));
    info.and_then(|info| rasp_write::read_to_string(&info).ok())
        .is_some_and(|info| {
            info.lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .and_then(|flags| flags.trim().chars().next_back())
                .is_some_and(|mode| matches!(mode, '1' | '2' | '5' | '6'))
        })
}

#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino(), meta.nlink()))
}

#[cfg(not(unix))]
const fn identity(_: &Path) -> Option<(u64, u64, u64)> {
    None
}

impl OpenFiles {
    pub(super) fn now() -> Self {
        let own = std::fs::read_link("/proc/self").ok();
        let mut processes = entries(Path::new("/proc"));
        processes.retain(|process| own.as_ref().is_none_or(|own| !process.ends_with(own)));
        let share = processes.len().div_ceil(MOST_THREADS).max(1);
        let handles: Vec<(PathBuf, PathBuf)> = std::thread::scope(|scope| {
            let mut threads = Vec::with_capacity(MOST_THREADS);
            let mut own = Vec::new();
            for processes in processes.chunks(share) {
                let work = || handles_of(processes);
                match std::thread::Builder::new().spawn_scoped(scope, work) {
                    Ok(thread) => threads.push(thread),
                    Err(_) => own.extend(work()),
                }
            }
            threads
                .into_iter()
                .filter_map(|thread| thread.join().ok())
                .flatten()
                .chain(own)
                .collect()
        });
        let mut open = Self::default();
        for (target, handle) in handles {
            open.0.entry(target).or_default().push(handle);
        }
        open
    }

    pub(super) fn from_now_on() -> Arc<Self> {
        let asked = Instant::now();
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((started, open)) = last.as_ref()
            && *started >= asked
        {
            return Arc::clone(open);
        }
        let started = Instant::now();
        let open = Arc::new(Self::now());
        *last = Some((started, Arc::clone(&open)));
        drop(last);
        open
    }

    pub(super) fn can_be_written(&self, file: &Path) -> bool {
        let is_still_open =
            |handle: &PathBuf| std::fs::read_link(handle).is_ok_and(|at| at == file);
        if self.0.get(file).is_some_and(|handles| {
            let mut handles = handles.iter();
            handles.any(|handle| writes(handle) && is_still_open(handle))
        }) {
            return true;
        }
        let Some(same) = identity(file) else {
            return false;
        };
        let has_other_names = same.2 > 1;
        self.0
            .iter()
            .filter(|(name, _)| has_other_names || has_lost_its_name(name))
            .flat_map(|(_, handles)| handles)
            .any(|handle| identity(handle) == Some(same) && writes(handle))
    }
}
