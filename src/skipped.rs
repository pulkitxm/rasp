use std::collections::{BTreeSet, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

const MIB: u64 = 1024 * 1024;
const MAX_MIB: u64 = 10;
pub(crate) const MAX_BYTES: u64 = MAX_MIB * MIB;

static REPORTED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static UNCHECKED: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());
static WANTED: OnceLock<HashSet<PathBuf>> = OnceLock::new();
static HAS_UNCHECKED: AtomicBool = AtomicBool::new(false);
static NAMES_UNREAD: AtomicBool = AtomicBool::new(false);
static MUST_READ_ALL: AtomicBool = AtomicBool::new(false);

pub(crate) fn must_read_all() {
    MUST_READ_ALL.store(true, Ordering::Relaxed);
}

pub(crate) fn name_unread() {
    NAMES_UNREAD.store(true, Ordering::Relaxed);
}

pub(crate) fn names_unread() -> bool {
    NAMES_UNREAD.load(Ordering::Relaxed)
}

pub(crate) fn note_unread(path: &Path, reason: &str) {
    UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((path.to_path_buf(), reason.to_owned()));
    if NAMES_UNREAD.load(Ordering::Relaxed) {
        report(path, &reason);
    }
}

pub(crate) fn has_unchecked() -> bool {
    HAS_UNCHECKED.load(Ordering::Relaxed)
        || UNCHECKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|(path, _)| may_be_wanted(path))
}

pub(crate) fn mark_unchecked() {
    HAS_UNCHECKED.store(true, Ordering::Relaxed);
}

pub(crate) fn unchecked(path: &Path, reason: &dyn std::fmt::Display) {
    UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((path.to_path_buf(), reason.to_string()));
    report(path, reason);
}

pub(crate) fn text(path: &Path) -> Option<String> {
    or_named(path, crate::engine::read_text(path))
}

pub(crate) fn text_in_any_encoding(path: &Path) -> Option<String> {
    let bytes = or_named(path, std::fs::read(path))?;
    let text = crate::engine::utf16(&bytes);
    Some(text.unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned()))
}

fn or_named<T>(path: &Path, read: std::io::Result<T>) -> Option<T> {
    use std::io::ErrorKind::{IsADirectory, NotADirectory, NotFound};

    read.map_err(|error| {
        if !path.is_dir() && !matches!(error.kind(), IsADirectory | NotADirectory | NotFound) {
            unchecked(path, &error);
        }
    })
    .ok()
}

pub(crate) fn parsed<T, E: std::fmt::Display>(
    path: &Path,
    text: &str,
    value: Result<T, E>,
) -> Option<T> {
    value
        .map_err(|error| {
            if !text.trim().is_empty() {
                unchecked(path, &format!("it does not parse: {error}"));
            }
        })
        .ok()
}

pub(crate) fn want_only(files: &HashSet<PathBuf>) {
    drop(WANTED.set(files.clone()));
}

fn may_be_wanted(path: &Path) -> bool {
    WANTED.get().is_none_or(|wanted| {
        let real = path.canonicalize();
        let real = real.as_deref().unwrap_or(path);
        wanted
            .iter()
            .any(|file| file.starts_with(real) || file.starts_with(path))
    })
}

pub(crate) fn unread() -> Vec<(PathBuf, String)> {
    let mut unread: Vec<_> = UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(path, _)| may_be_wanted(path))
        .cloned()
        .collect();
    unread.sort();
    unread.dedup_by(|next, first| next.0 == first.0);
    unread
}

pub(crate) fn failures() -> Vec<crate::engine::ToolFailure> {
    as_failures(unread())
}

pub(crate) fn as_failures(unread: Vec<(PathBuf, String)>) -> Vec<crate::engine::ToolFailure> {
    unread
        .into_iter()
        .map(|(path, reason)| crate::engine::ToolFailure {
            tool: "rasp".to_owned(),
            problem: crate::engine::Problem::FileFailed,
            message: format!("{}: {reason}", shown(&path)),
            fatal: true,
        })
        .collect()
}

pub(crate) fn forget() {
    UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    HAS_UNCHECKED.store(false, Ordering::Relaxed);
}

pub(crate) fn settle(code: ExitCode) -> ExitCode {
    if has_unchecked() && MUST_READ_ALL.load(Ordering::Relaxed) {
        ExitCode::from(2)
    } else {
        code
    }
}

pub(crate) fn report(path: &Path, reason: &dyn std::fmt::Display) {
    let first = REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf());
    if first {
        drop(writeln!(
            std::io::stderr().lock(),
            "warning: skipped {}: {reason}",
            shown(path)
        ));
    }
}

pub(crate) fn walk_failed(path: &Path, error: &std::io::Error) {
    if error.kind() == std::io::ErrorKind::NotFound {
        report(path, error);
    } else {
        unchecked(path, error);
    }
}

pub(crate) fn or_walk_error<T>(entry: Result<T, ignore::Error>) -> Option<T> {
    entry.map_err(|error| walk_error(&error)).ok()
}

pub(crate) fn walk_error(error: &ignore::Error) {
    match error {
        ignore::Error::WithPath { path, err } if is_io(err) => unchecked(path, &reason(err)),
        ignore::Error::WithPath { path, err } => report(path, &reason(err)),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            walk_error(err);
        }
        ignore::Error::Partial(errors) => errors.iter().for_each(walk_error),
        ignore::Error::Loop { child, .. } => report(child, &"it is a symlink loop"),
        other => drop(writeln!(std::io::stderr().lock(), "warning: {other}")),
    }
}

pub(crate) fn read_error(path: &Path, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::NotFound {
        unchecked(path, error);
    }
}

fn over_limit(len: u64) -> Option<u64> {
    (len > MAX_BYTES).then(|| len.div_ceil(MIB))
}

pub(crate) fn size_over_limit(len: u64) -> Option<String> {
    Some(format!(
        "is {} MiB, over the {MAX_MIB} MiB limit",
        over_limit(len)?
    ))
}

pub(crate) fn too_large(path: &Path, len: u64) -> bool {
    let large = over_limit(len);
    if let Some(size) = large {
        unchecked(path, &format!("{size} MiB is over the {MAX_MIB} MiB limit"));
    }
    large.is_some()
}

fn is_io(error: &ignore::Error) -> bool {
    match error {
        ignore::Error::Io(error) => error.kind() != std::io::ErrorKind::NotFound,
        ignore::Error::WithDepth { err, .. }
        | ignore::Error::WithLineNumber { err, .. }
        | ignore::Error::WithPath { err, .. } => is_io(err),
        _ => false,
    }
}

fn reason(error: &ignore::Error) -> String {
    match error {
        ignore::Error::Io(error) => error.to_string(),
        ignore::Error::WithDepth { err, .. }
        | ignore::Error::WithLineNumber { err, .. }
        | ignore::Error::WithPath { err, .. } => reason(err),
        other => other.to_string(),
    }
}

pub(crate) fn shown(path: &Path) -> String {
    let relative = std::env::current_dir().ok().and_then(|cwd| {
        let canonical = cwd.canonicalize().ok();
        [Some(cwd), canonical]
            .into_iter()
            .flatten()
            .find_map(|base| path.strip_prefix(base).ok().map(Path::to_path_buf))
    });
    let shown = relative
        .as_deref()
        .unwrap_or_else(|| dunce::simplified(path));
    let text = crate::slash::path(shown);
    if text.is_empty() {
        ".".to_owned()
    } else {
        text.trim_start_matches("./").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_error_names_the_innermost_reason() {
        let error = ignore::Error::WithDepth {
            depth: 1,
            err: Box::new(ignore::Error::Io(std::io::Error::from(
                std::io::ErrorKind::PermissionDenied,
            ))),
        };
        assert_eq!(reason(&error), "permission denied");
    }

    #[test]
    fn sizes_over_the_limit_are_reported_in_mebibytes() {
        assert!(!too_large(Path::new("small.js"), MAX_BYTES));
        assert!(too_large(Path::new("big.js"), MAX_BYTES + 1));
    }
}
