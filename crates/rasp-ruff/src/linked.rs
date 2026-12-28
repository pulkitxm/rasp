use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use rasp_write::{Fix, Twins};
use ruff_workspace::Settings;
use ruff_workspace::resolver::{ResolvedFile, match_exclusion};

#[derive(Default)]
pub(crate) struct Unwritten {
    waits: bool,
    fix: OnceLock<Fix>,
}

#[derive(Default)]
struct Rehearsal {
    fixes: Vec<Fix>,
    checked: Vec<PathBuf>,
}

static REHEARSAL: Mutex<Option<Rehearsal>> = Mutex::new(None);
static REFUSED: Mutex<BTreeMap<PathBuf, PathBuf>> = Mutex::new(BTreeMap::new());

static IS_REHEARSING: AtomicBool = AtomicBool::new(false);
static SAID_AHEAD: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn is_rehearsing() -> bool {
    IS_REHEARSING.load(Ordering::SeqCst)
}

pub(crate) fn is_news(level: log::Level, text: impl FnOnce() -> String) -> bool {
    let is_warning = level == log::Level::Warn;
    if is_rehearsing() {
        if is_warning {
            lock(&SAID_AHEAD).push(text());
        }
        return is_warning;
    }
    if !is_warning {
        return true;
    }
    let mut said = lock(&SAID_AHEAD);
    if said.is_empty() {
        return true;
    }
    let text = text();
    let known = said.iter().position(|known| *known == text);
    known.map(|known| said.swap_remove(known)).is_none()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn rehearse<T>(runs: impl FnOnce() -> T) -> T {
    lock(&REFUSED).clear();
    lock(&SAID_AHEAD).clear();
    *lock(&REHEARSAL) = Some(Rehearsal::default());
    IS_REHEARSING.store(true, Ordering::SeqCst);
    let done = runs();
    IS_REHEARSING.store(false, Ordering::SeqCst);
    let Rehearsal { fixes, checked } = lock(&REHEARSAL).take().unwrap_or_default();
    let checked = checked.iter().map(PathBuf::as_path);
    *lock(&REFUSED) = rasp_write::disputes(&fixes, checked);
    done
}

pub(crate) fn update_and(
    path: &Path,
    read: &[u8],
    contents: impl Into<Vec<u8>>,
    unwritten: &Unwritten,
    written: impl FnOnce(),
) -> io::Result<()> {
    let contents = contents.into();
    if unwritten.waits || !rasp_write::update_unless_linked_and(path, read, &contents, written)? {
        _ = unwritten.fix.set(Fix::new(path, read, contents));
    }
    Ok(())
}

impl Unwritten {
    pub(crate) fn is_written(&self) -> bool {
        self.fix.get().is_none()
    }
}

pub(crate) struct Linked<T> {
    waiting: Mutex<Vec<(Fix, T)>>,
    twins: Twins,
}

impl<T> Linked<T> {
    pub(crate) fn new<E>(files: &[Result<ResolvedFile, E>], may_write: bool) -> Self {
        let files = files.iter().flatten().map(ResolvedFile::path);
        Self {
            waiting: Mutex::new(Vec::new()),
            twins: Twins::among(files.filter(|_| may_write)),
        }
    }

    pub(crate) fn unwritten(&self, path: &Path) -> Unwritten {
        Unwritten {
            waits: self.twins.has(path),
            fix: OnceLock::new(),
        }
    }

    pub(crate) fn hold(&self, unwritten: Unwritten, outcome: T) -> Option<T> {
        let Some(fix) = unwritten.fix.into_inner() else {
            return Some(outcome);
        };
        lock(&self.waiting).push((fix, outcome));
        None
    }

    pub(crate) fn write<'a>(
        self,
        checked: impl IntoIterator<Item = &'a ResolvedFile>,
    ) -> impl Iterator<Item = (Fix, T, io::Result<()>)> {
        let waiting = self
            .waiting
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let checked = checked.into_iter().map(ResolvedFile::path);
        let refused = std::mem::take(&mut *lock(&REFUSED));
        let (left, waiting): (Vec<_>, Vec<_>) = waiting
            .into_iter()
            .partition(|(fix, _)| refused.contains_key(&fix.path));
        let (fixes, outcomes): (Vec<_>, Vec<_>) = waiting.into_iter().unzip();
        let written = if let Some(rehearsal) = lock(&REHEARSAL).as_mut() {
            rehearsal.checked.extend(checked.map(Path::to_path_buf));
            rehearsal.fixes.extend(fixes.iter().cloned());
            fixes.iter().map(|_| Ok(())).collect()
        } else {
            rasp_write::update_linked(&fixes, checked)
        };
        let left: Vec<_> = left
            .into_iter()
            .filter_map(|(fix, outcome)| {
                let settled = rasp_write::refuse(&fix, refused.get(&fix.path)?);
                Some((fix, outcome, settled))
            })
            .collect();
        *lock(&REFUSED) = refused;
        fixes
            .into_iter()
            .zip(outcomes)
            .zip(written)
            .map(|((fix, outcome), written)| (fix, outcome, written))
            .chain(left)
    }
}

pub(crate) fn is_excluded(
    file: &ResolvedFile,
    settings: &Settings,
    excluded: &ruff_linter::settings::types::FilePatternSet,
) -> bool {
    (settings.file_resolver.force_exclude || !file.is_root())
        && match_exclusion(file.path(), file.file_name(), excluded)
}
