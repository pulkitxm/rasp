use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rasp_write::Previewed;
pub(crate) use rasp_write::{Fix, Writers, changed, replace_without_gap};
use serde::Serialize;
use serde::de::DeserializeOwned;

const MARK: &str = "\u{feff}";

pub(crate) const NOT_TAKEN_BACK: &str = "its fix could not be taken out";

const BETWEEN_TRIES: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(10);
const PATIENCE_AT_THE_END: Duration = Duration::from_secs(1);

static COUNTED_FROM: Mutex<Option<BTreeSet<PathBuf>>> = Mutex::new(None);
static TRIALS: Mutex<BTreeMap<PathBuf, Trial>> = Mutex::new(BTreeMap::new());

pub(crate) struct Trial {
    before: String,
    after: String,
}

fn trials() -> MutexGuard<'static, BTreeMap<PathBuf, Trial>> {
    TRIALS.lock().unwrap_or_else(PoisonError::into_inner)
}

const UPDATED: &str = "updated files";
const FIXED: &str = "fixed problems";
const PREVIEWED: &str = "previewed changes";

fn earlier<T: DeserializeOwned>(what: &str) -> Option<T> {
    serde_json::from_str(rasp_crash::kept(what, Path::new("."))?).ok()
}

fn keep_all<T: Serialize>(what: &'static str, all: &T) {
    if let Ok(all) = serde_json::to_string(all) {
        rasp_crash::keep(what, Path::new("."), all);
    }
}

fn fixed_before() -> Vec<(PathBuf, usize)> {
    earlier(FIXED).unwrap_or_default()
}

pub(crate) fn take_fixed() -> rasp_write::Tally {
    for (path, problems) in fixed_before() {
        rasp_write::note_fixed(&path, problems);
    }
    rasp_write::take_fixed()
}

pub(crate) fn preview() {
    rasp_write::preview();
    let changes: Vec<(PathBuf, Vec<u8>, Vec<u8>)> = earlier(PREVIEWED).unwrap_or_default();
    let changes = changes.into_iter().map(|(path, before, after)| Previewed {
        path,
        before,
        after,
    });
    rasp_write::preview_again(changes.collect());
}

pub(crate) fn count_updated_files() {
    *COUNTED_FROM.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(rasp_write::updated_files());
}

pub(crate) fn updated_files() -> BTreeSet<String> {
    let mut updated: BTreeSet<String> = earlier(UPDATED).unwrap_or_default();
    let from = COUNTED_FROM
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if let Some(from) = from {
        let now = rasp_write::updated_files();
        let new = now.difference(&from);
        updated.extend(new.map(|path| path.to_string_lossy().into_owned()));
    }
    updated
}

pub(crate) fn keep_what_was_written() {
    keep_all(UPDATED, &updated_files());
    let mut fixed = fixed_before();
    fixed.extend(rasp_write::fixed_so_far());
    fixed.retain(|(path, _)| path.to_str().is_some());
    keep_all(FIXED, &fixed);
    if rasp_write::is_previewing() {
        let changes = rasp_write::previewed_so_far();
        let changes = changes
            .into_iter()
            .filter(|change| change.path.to_str().is_some())
            .map(|change| (change.path, change.before, change.after));
        keep_all(PREVIEWED, &changes.collect::<Vec<_>>());
    }
}

pub(crate) fn try_out(path: &Path, before: &str, after: &str) -> io::Result<()> {
    #[cfg(windows)]
    crate::child::clean_up_after_ctrl_c();
    let mut trials = trials();
    update(path, before, after)?;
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
            return undone;
        }
        drop(trials);
        std::thread::sleep(BETWEEN_TRIES);
    }
}

fn undo(path: &Path, trial: &Trial) -> io::Result<()> {
    rasp_write::update(path, &trial.after, &trial.before).or_else(|error| {
        let is_back = std::fs::read(path).map_or_else(
            |error| error.kind() == io::ErrorKind::NotFound,
            |now| now == trial.before.as_bytes(),
        );
        if is_back { Ok(()) } else { Err(error) }
    })
}

pub(crate) type Trials = Option<MutexGuard<'static, BTreeMap<PathBuf, Trial>>>;

pub(crate) fn no_more_trials(patience: Duration) -> Trials {
    crate::child::held_within(&TRIALS, patience)
}

pub(crate) fn take_back_all(trials: &Trials) {
    let started = Instant::now();
    for (path, trial) in trials.iter().flat_map(|trials| trials.iter()) {
        let mut undone = undo(path, trial);
        while undone
            .as_ref()
            .is_err_and(|error| error.to_string() == rasp_write::HELD)
            && started.elapsed() < PATIENCE_AT_THE_END
        {
            std::thread::sleep(BETWEEN_TRIES);
            undone = undo(path, trial);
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
        "rasp: {} has a fix that clippy did not confirm, and {NOT_TAKEN_BACK}: {error}\n",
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
    crate::child::watch_signals();
    rasp_write::replace(path, contents)
}

pub(crate) fn replace_this_name(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::replace_this_name(path, contents)
}

pub(crate) fn save_unless_linked(fix: &Fix) -> io::Result<bool> {
    crate::child::watch_signals();
    rasp_write::save_unless_linked(fix)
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
    written: impl Fn(),
) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::update_and(path, read, contents, written)
}

pub(crate) fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    crate::child::watch_signals();
    rasp_write::create_new(path, contents)
}

pub(crate) fn text_before(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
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

#[derive(Debug, Clone)]
pub(crate) enum Seen {
    Text(u64),
    Link(PathBuf),
    Unread,
}

impl Seen {
    pub(crate) fn at(path: &Path) -> Self {
        std::fs::read_link(path).map_or_else(
            |_| {
                let text = path.is_file().then(|| std::fs::read(path).ok()).flatten();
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
                let text = std::fs::read(path)?;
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
            path.display()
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
    let now = std::fs::read(path)?;
    let is_marked = now
        .strip_prefix(MARK.as_bytes())
        .is_some_and(|text| text == read.as_bytes());
    Ok(is_marked.then_some(now))
}

pub(crate) fn writers() -> Writers {
    crate::child::watch_signals();
    Writers::default()
}

pub(crate) fn formatted() -> Writers {
    crate::child::watch_signals();
    Writers::of_whole_texts()
}
