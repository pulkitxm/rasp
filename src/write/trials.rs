use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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
    super::update(path, before, after)?;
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
        if !is_held(&undone) || started.elapsed() > PATIENCE {
            drop(trials.remove(path));
            drop(trials);
            return undone;
        }
        drop(trials);
        std::thread::sleep(BETWEEN_TRIES);
    }
}

fn is_held(undone: &io::Result<()>) -> bool {
    undone
        .as_ref()
        .is_err_and(|error| error.to_string() == rasp_write::HELD)
}

fn undo(path: &Path, trial: &Trial) -> io::Result<()> {
    let is_back = std::fs::read(path).map_or_else(
        |error| error.kind() == io::ErrorKind::NotFound,
        |now| now == trial.before.as_bytes(),
    );
    if is_back {
        return Ok(());
    }
    rasp_write::update(path, &trial.after, &trial.before)
}

#[cfg(unix)]
pub(crate) fn no_more() -> impl FnOnce() -> MutexGuard<'static, BTreeMap<PathBuf, Trial>> {
    let trials = trials();
    move || {
        let started = Instant::now();
        for (path, trial) in trials.iter() {
            let mut undone = undo(path, trial);
            while is_held(&undone) && started.elapsed() < PATIENCE_AT_THE_END {
                std::thread::sleep(BETWEEN_TRIES);
                undone = undo(path, trial);
            }
            if let Err(error) = undone {
                tell(path, &error);
            }
        }
        trials
    }
}

#[cfg(unix)]
fn tell(path: &Path, error: &io::Error) {
    use std::io::Write as _;
    use std::os::fd::AsFd as _;

    let text = format!(
        "rasp: {} has a fix that clippy did not confirm, and {}: {error}\n",
        path.display(),
        crate::tools::NOT_TAKEN_OUT
    );
    if let Ok(unlocked) = io::stderr().as_fd().try_clone_to_owned() {
        drop(std::fs::File::from(unlocked).write_all(text.as_bytes()));
    }
}
