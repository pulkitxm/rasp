use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub(crate) const NOT_TAKEN_BACK: &str = "a fix that does not build could not be taken back";

const BETWEEN_TRIES: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(10);
#[cfg(unix)]
const PATIENCE_AT_THE_END: Duration = Duration::from_secs(1);

static TRIALS: Mutex<BTreeMap<PathBuf, Trial>> = Mutex::new(BTreeMap::new());

pub(crate) struct Trial {
    before: String,
    after: String,
}

fn trials() -> MutexGuard<'static, BTreeMap<PathBuf, Trial>> {
    TRIALS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn try_out(path: &Path, before: &str, after: &str) -> io::Result<()> {
    let mut trials = trials();
    replace_unchanged(path, before, after)?;
    let trial = Trial {
        before: before.to_owned(),
        after: after.to_owned(),
    };
    drop(trials.insert(path.to_path_buf(), trial));
    drop(trials);
    Ok(())
}

pub(crate) fn keep(path: &Path) {
    drop(trials().remove(path));
}

pub(crate) fn take_back(path: &Path) -> io::Result<()> {
    let started = Instant::now();
    loop {
        let mut trials = trials();
        let undone = trials.get(path).map_or(Ok(()), |trial| undo(path, trial));
        let is_held = undone
            .as_ref()
            .is_err_and(|error| error.to_string() == rasp_write::HELD);
        if !is_held || started.elapsed() > PATIENCE {
            drop(trials.remove(path));
            drop(trials);
            return match undone {
                Err(error) if is_held => {
                    Err(io::Error::other(format!("{NOT_TAKEN_BACK}: {error}")))
                }
                undone => undone,
            };
        }
        drop(trials);
        std::thread::sleep(BETWEEN_TRIES);
    }
}

fn undo(path: &Path, trial: &Trial) -> io::Result<()> {
    rasp_write::replace_unchanged(path, &trial.after, &trial.before)
}

#[cfg(unix)]
pub(crate) fn no_more_trials() -> impl FnOnce() -> MutexGuard<'static, BTreeMap<PathBuf, Trial>> {
    let trials = trials();
    move || {
        let started = Instant::now();
        for (path, trial) in trials.iter() {
            while undo(path, trial).is_err_and(|error| error.to_string() == rasp_write::HELD)
                && started.elapsed() < PATIENCE_AT_THE_END
            {
                std::thread::sleep(BETWEEN_TRIES);
            }
        }
        trials
    }
}

pub(crate) fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace(path, contents)
}

pub(crate) fn replace_unchanged(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_unchanged(path, read, contents)
}

pub(crate) fn put_back(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::put_back(path, read, contents)
}
