use std::collections::BTreeMap;
use std::fs::Permissions;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub(crate) use rasp_write::{Fix, Writers, changed, replace_without_gap};

use crate::child::{Blocked, held_within};

const MARK: &str = "\u{feff}";

pub(crate) const NOT_TAKEN_BACK: &str = "its fix could not be taken out";

const BETWEEN_TRIES: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(10);
const LONGEST_TRIAL: Duration = Duration::from_secs(20);
const PATIENCE_AT_THE_END: Duration = Duration::from_secs(1);

static TRIALS: Mutex<BTreeMap<PathBuf, Trial>> = Mutex::new(BTreeMap::new());

pub(crate) struct Trial {
    before: Option<String>,
    after: Option<String>,
    target: Option<PathBuf>,
    mode: Option<Permissions>,
}

fn trials() -> MutexGuard<'static, BTreeMap<PathBuf, Trial>> {
    let trials = TRIALS.lock().unwrap_or_else(PoisonError::into_inner);
    if crate::child::rasp_ends() {
        drop(trials);
        crate::crash::stay_here();
    }
    trials
}

pub(crate) fn try_out(path: &Path, before: &str, after: &str) -> io::Result<()> {
    #[cfg(windows)]
    crate::child::clean_up_after_ctrl_c();
    let mut trials = trials();
    update(path, before, after)?;
    let trial = Trial {
        before: Some(before.to_owned()),
        after: Some(after.to_owned()),
        target: None,
        mode: None,
    };
    drop(trials.insert(path.to_path_buf(), trial));
    drop(trials);
    Ok(())
}

pub(crate) fn on_trial(path: &Path, save: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    #[cfg(windows)]
    crate::child::clean_up_after_ctrl_c();
    crate::child::watch_signals();
    let mut trials = trials();
    let (before, target) = (whole_text(path)?, std::fs::read_link(path).ok());
    let mode = mode_of(path);
    save()?;
    let after = whole_text(path)?;
    trials
        .entry(path.to_path_buf())
        .or_insert(Trial {
            before,
            after: None,
            target,
            mode,
        })
        .after = after;
    drop(trials);
    Ok(())
}

fn whole_text(path: &Path) -> io::Result<Option<String>> {
    match rasp_write::read_disk_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

pub(crate) fn keep(path: &Path) {
    keep_all(std::iter::once(path));
}

pub(crate) fn keep_all<'a>(paths: impl Iterator<Item = &'a Path>) {
    let mut trials = trials();
    for path in paths {
        drop(trials.remove(path));
    }
}

pub(crate) fn take_back(path: &Path) -> io::Result<()> {
    let started = Instant::now();
    loop {
        let mut trials = trials();
        let undone = trials
            .get(path)
            .map_or(Ok(()), |trial| undo(path, trial, None));
        let is_held = undone
            .as_ref()
            .is_err_and(|error| error.to_string() == rasp_write::HELD);
        if !is_held || started.elapsed() > PATIENCE {
            drop(trials.remove(path));
            drop(trials);
            return undone;
        }
        drop(trials);
        std::thread::sleep(BETWEEN_TRIES);
    }
}

fn undo(path: &Path, trial: &Trial, written: Option<&Blocked>) -> io::Result<()> {
    let undone = match (&trial.before, &trial.after) {
        (Some(before), Some(after)) => written.map_or_else(
            || rasp_write::update(path, after, before),
            |written| rasp_write::update_while_blocked(written, path, after, before),
        ),
        (None, Some(after)) => whole_text(path).and_then(|now| {
            if now.as_ref() == Some(after) {
                std::fs::remove_file(path)
            } else {
                Err(io::Error::other("somebody changed it"))
            }
        }),
        (Some(before), None) => put_back(path, before, trial),
        (None, None) => Ok(()),
    };
    undone.or_else(|error| {
        let is_back = rasp_write::read_disk(path).map_or_else(
            |error| error.kind() == io::ErrorKind::NotFound,
            |now| Some(now.as_slice()) == trial.before.as_deref().map(str::as_bytes),
        );
        if is_back { Ok(()) } else { Err(error) }
    })
}

fn put_back(path: &Path, before: &str, trial: &Trial) -> io::Result<()> {
    if let Some(target) = trial.target.as_deref() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, path);
        #[cfg(windows)]
        return std::os::windows::fs::symlink_file(target, path);
    }
    let mut file = std::fs::File::create_new(path)?;
    if let Some(mode) = trial.mode.clone() {
        file.set_permissions(mode)?;
    }
    file.write_all(before.as_bytes())
}

pub(crate) fn mode_of(path: &Path) -> Option<Permissions> {
    path.metadata().ok().map(|file| file.permissions())
}

pub(crate) fn end_trials(stop_the_tools: impl FnOnce(), written: Option<&Blocked>) {
    let trials = held_within(&TRIALS, LONGEST_TRIAL);
    stop_the_tools();
    let started = Instant::now();
    for (path, trial) in trials.iter().flat_map(|trials| trials.iter()) {
        let mut undone = undo(path, trial, written);
        while undone
            .as_ref()
            .is_err_and(|error| error.to_string() == rasp_write::HELD)
            && started.elapsed() < PATIENCE_AT_THE_END
        {
            std::thread::sleep(BETWEEN_TRIES);
            undone = undo(path, trial, written);
        }
        if let Err(error) = undone {
            tell(path, &error);
        }
    }
}

fn tell(path: &Path, error: &io::Error) {
    #[cfg(unix)]
    use std::os::fd::AsFd as _;
    #[cfg(windows)]
    use std::os::windows::io::AsHandle as _;

    let text = format!(
        "rasp: {} has a change that was not confirmed, and {NOT_TAKEN_BACK}: {error}\n",
        path.display()
    );
    #[cfg(unix)]
    let unlocked = io::stderr().as_fd().try_clone_to_owned();
    #[cfg(windows)]
    let unlocked = io::stderr().as_handle().try_clone_to_owned();
    if let Ok(unlocked) = unlocked {
        drop(std::fs::File::from(unlocked).write_all(text.as_bytes()));
    }
}

pub(crate) fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    replace_and(path, contents, || {})
}

pub(crate) fn replace_and(
    path: &Path,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_and(path, contents, written)
}

pub(crate) fn replace_this_name(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_this_name(path, contents)
}

pub(crate) fn update_unless_linked(
    path: &Path,
    read: &str,
    contents: &str,
    written: impl FnOnce(),
) -> io::Result<bool> {
    crate::child::watch_signals();
    rasp_write::update_unless_linked_and(path, read, contents, written)
}

pub(crate) struct Linked<T> {
    pub(crate) fix: Fix,
    pub(crate) held: T,
}

pub(crate) fn update_linked<'a, T>(
    linked: Vec<Linked<T>>,
    checked: impl IntoIterator<Item = &'a Path>,
) -> impl Iterator<Item = (T, PathBuf, io::Result<()>)> {
    let (fixes, held): (Vec<_>, Vec<_>) = linked
        .into_iter()
        .map(|linked| (linked.fix, linked.held))
        .unzip();
    let written = rasp_write::update_linked(&fixes, checked);
    held.into_iter()
        .zip(fixes)
        .zip(written)
        .map(|((held, fix), written)| (held, fix.path, written))
}

pub(crate) fn update_all<'a>(
    fixes: &[Fix],
    checked: impl IntoIterator<Item = &'a Path>,
) -> Vec<io::Result<()>> {
    crate::child::watch_signals();
    rasp_write::update_all(fixes, checked)
}

pub(crate) fn update(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    update_and(path, read, contents, || {})
}

pub(crate) fn update_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::update_and(path, read, contents, written)
}

pub(crate) fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::create_new(path, contents)
}

pub(crate) fn text_before(path: &Path) -> io::Result<Option<String>> {
    match rasp_write::read_disk_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(|text| Some(text.trim_start_matches(MARK).to_owned())),
    }
}

pub(crate) fn amend(path: &Path, read: Option<&str>, contents: &str) -> io::Result<()> {
    let Some(read) = read else {
        return create_new(path, contents);
    };
    let fix = amended(path, read, contents)?;
    crate::child::watch_signals();
    rasp_write::update(path, fix.read, fix.contents)
}

pub(crate) fn amended(path: &Path, read: &str, contents: &str) -> io::Result<Fix> {
    Ok(marked(path, read)?.map_or_else(
        || Fix::new(path, read, contents),
        |now| {
            let contents = [MARK, contents.trim_start_matches(MARK)].concat();
            Fix::new(path, now, contents)
        },
    ))
}

pub(crate) fn remove(path: &Path, read: &str) -> io::Result<()> {
    let now = marked(path, read)?;
    take_away(path, now.as_deref().unwrap_or(read.as_bytes()))
}

pub(crate) fn take_away(path: &Path, read: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::remove(path, read)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seen {
    Text(u64),
    Link(PathBuf),
    Unread,
}

impl Seen {
    pub(crate) fn at(path: &Path) -> Self {
        std::fs::read_link(path).map_or_else(
            |_| {
                let text = path
                    .is_file()
                    .then(|| rasp_write::read_disk(path).ok())
                    .flatten();
                text.map_or(Self::Unread, |text| Self::Text(digest(&text)))
            },
            Self::Link,
        )
    }

    pub(crate) fn remove(&self, path: &Path) -> io::Result<()> {
        match self {
            Self::Link(target) => {
                crate::child::watch_signals();
                rasp_write::remove_link(path, target)
            }
            Self::Text(seen) => {
                let text = rasp_write::read_disk(path)?;
                if digest(&text) == *seen {
                    take_away(path, text)
                } else {
                    Err(changed())
                }
            }
            Self::Unread => Err(io::Error::other("rasp could not read it")),
        }
    }
}

fn digest(text: &[u8]) -> u64 {
    twox_hash::XxHash3_64::oneshot(text)
}

pub(crate) fn name_unsaved() -> ExitCode {
    let unsaved = rasp_write::unsaved();
    for path in &unsaved {
        drop(writeln!(
            io::stderr().lock(),
            "rasp: {} could not be saved; run rasp again",
            crate::style::visible(&path.display().to_string())
        ));
    }
    ExitCode::from(if unsaved.is_empty() { 0 } else { 2 })
}

pub(crate) fn name_left_texts() {
    if let Ok(folder) = std::env::current_dir() {
        rasp_write::sweep(&folder);
    }
    let left = rasp_write::left_texts();
    for path in left.iter().filter(|path| path.symlink_metadata().is_ok()) {
        drop(writeln!(
            io::stderr().lock(),
            "warning: a run of rasp that was stopped, or is still running, left a text in {}, and it may be yours; when no rasp is running, move it back or delete it",
            dunce::simplified(path).display()
        ));
    }
}

fn marked(path: &Path, read: &str) -> io::Result<Option<Vec<u8>>> {
    let now = rasp_write::read_disk(path)?;
    let is_marked = now
        .strip_prefix(MARK.as_bytes())
        .is_some_and(|text| text == read.as_bytes());
    Ok(is_marked.then_some(now))
}

pub(crate) fn writers() -> Writers {
    crate::child::watch_signals();
    Writers::default()
}

pub(crate) fn settling_names() -> Writers {
    crate::child::watch_signals();
    Writers::that_settle_names()
}

pub(crate) fn formatted() -> Writers {
    crate::child::watch_signals();
    Writers::of_whole_texts()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::TryLockError;

    #[test]
    fn no_stop_comes_between_the_files_of_a_move_that_is_kept() {
        let paths = ["old.json", "rasp.toml"].map(Path::new);
        let is_locked = || matches!(super::TRIALS.try_lock(), Err(TryLockError::WouldBlock));
        let under_one_lock = |_: &&Path| assert!(is_locked());
        super::keep_all(paths.into_iter().inspect(under_one_lock));
    }
}
