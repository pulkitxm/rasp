use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::engine::Problem;

const MIB: u64 = 1024 * 1024;
const MAX_MIB: u64 = 10;
pub(crate) const MAX_BYTES: u64 = MAX_MIB * MIB;

static ANY: AtomicBool = AtomicBool::new(false);

pub(crate) fn unchecked(path: &Path, reason: &dyn std::fmt::Display) {
    _ = enter(&UNCHECKED, path, reason);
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
    named(path, read).ok()
}

pub(crate) fn named<T>(path: &Path, read: std::io::Result<T>) -> std::io::Result<T> {
    use std::io::ErrorKind::{InvalidData, IsADirectory, NotADirectory, NotFound};

    read.inspect_err(|error| match error.kind() {
        InvalidData => unchecked(path, &"it is not UTF-8 text"),
        IsADirectory | NotADirectory | NotFound => {}
        _ if path.is_dir() => {}
        _ => unread(path, error),
    })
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

pub(crate) fn any() -> bool {
    ANY.load(Ordering::Relaxed)
}

type Ledger = Mutex<BTreeMap<PathBuf, String>>;

static REPORTED: Ledger = Mutex::new(BTreeMap::new());
static LEFT_OUT: Ledger = Mutex::new(BTreeMap::new());
static WALK: Ledger = Mutex::new(BTreeMap::new());
static UNREAD: Ledger = Mutex::new(BTreeMap::new());
static UNCHECKED: Ledger = Mutex::new(BTreeMap::new());
static UNSAVED: Ledger = Mutex::new(BTreeMap::new());
static EXCLUDED: Mutex<BTreeMap<PathBuf, (PathBuf, globset::GlobSet)>> =
    Mutex::new(BTreeMap::new());
static ONLY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Skipped {
    pub(crate) path: String,
    pub(crate) reason: String,
    #[serde(skip)]
    pub(crate) said: bool,
    #[serde(
        default,
        rename = "byDesign",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) by_design: bool,
}

pub(crate) const REMOVED: &str = "removed while rasp was running";

pub(crate) const LEFT_OUT_BY_TYPOS: &str = "left out by typos' file policy";

pub(crate) const TURNED_OFF: &str = "turned off in the config";
pub(crate) const IGNORE_UNKNOWN: &str = "RASP_IGNORE_UNKNOWN";

pub(crate) const NAME: &str = "its name is not UTF-8";
pub(crate) const LEADS_NOWHERE: &str = "it is a link that leads nowhere";
pub(crate) const IGNORED: &str = "is listed in an ignore file";
pub(crate) const IGNORED_BY_RUSTFMT: &str = "is left out by `ignore` in the rustfmt config";
pub(crate) const LEFT_OUT_BY_SWIFTLINT: &str = "left out by .swiftlint.yml";

pub(crate) const IGNORED_BY_SWIFT_FORMAT: &str = "is listed in .swift-format-ignore";

pub(crate) fn is_left_out_by_project(file: &Skipped) -> bool {
    [IGNORED_BY_RUSTFMT, IGNORED_BY_SWIFT_FORMAT].contains(&file.reason.as_str())
}

const BY_DESIGN: [&str; 12] = [
    "lock file",
    "minified",
    "generated",
    "encrypted",
    "binary",
    REMOVED,
    LEFT_OUT_BY_TYPOS,
    TURNED_OFF,
    IGNORED,
    IGNORED_BY_RUSTFMT,
    IGNORED_BY_SWIFT_FORMAT,
    LEFT_OUT_BY_SWIFTLINT,
];

impl Skipped {
    pub(crate) fn new(path: &str, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        let by_design = BY_DESIGN.contains(&reason.as_str());
        Self {
            path: path.to_owned(),
            reason,
            said: false,
            by_design,
        }
    }

    pub(crate) fn by_design(path: &str, reason: impl Into<String>) -> Self {
        Self {
            by_design: true,
            ..Self::new(path, reason)
        }
    }
}

fn enter(ledger: &Ledger, path: &Path, reason: &dyn std::fmt::Display) -> bool {
    ANY.store(true, Ordering::Relaxed);
    let mut entries = ledger.lock().unwrap_or_else(PoisonError::into_inner);
    let known = entries.len();
    _ = entries
        .entry(path.to_path_buf())
        .or_insert_with(|| reason.to_string());
    entries.len() > known
}

fn entries(ledger: &Ledger) -> Vec<(PathBuf, String)> {
    ledger
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(path, reason)| (path.clone(), reason.clone()))
        .collect()
}

pub(crate) fn reported(root: &Path) -> Vec<Skipped> {
    let said = entries(&REPORTED)
        .into_iter()
        .map(|(path, reason)| Skipped {
            said: true,
            ..Skipped::new(&crate::engine::relative(root, &path), reason)
        });
    let left_out = entries(&LEFT_OUT)
        .into_iter()
        .map(|(path, reason)| Skipped {
            said: true,
            ..Skipped::by_design(&crate::engine::relative(root, &path), reason)
        });
    said.chain(left_out).collect()
}

pub(crate) fn leave_out(path: &Path, reason: &str) {
    _ = enter(&LEFT_OUT, path, &reason);
}

pub(crate) fn start_afresh() {
    for ledger in [&REPORTED, &LEFT_OUT, &WALK, &UNREAD, &UNCHECKED, &UNSAVED] {
        ledger
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(crate) fn unread(path: &Path, error: &std::io::Error) {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        _ = enter(&UNREAD, path, &"permission denied");
    } else {
        _ = enter(&UNREAD, path, error);
    }
}

pub(crate) fn unsaved(path: &Path, error: &std::io::Error) {
    _ = enter(&UNSAVED, path, error);
}

pub(crate) fn is_closed(path: &Path, error: &std::io::Error) -> bool {
    let closed = error.kind() == std::io::ErrorKind::PermissionDenied;
    if closed {
        unread(path, error);
    }
    closed
}

pub(crate) fn take_unread() -> Vec<(PathBuf, String)> {
    std::mem::take(&mut *UNREAD.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .filter(|(path, _)| is_wanted(path))
        .collect()
}

pub(crate) fn unread_so_far() -> Vec<String> {
    let unread = entries(&UNREAD).into_iter();
    let mut found: Vec<String> = unread
        .filter(|(path, _)| is_wanted(path))
        .map(|(path, reason)| unread_message(&path, &reason))
        .collect();
    found.extend(unchecked_so_far());
    found
}

pub(crate) fn all_unread() -> Vec<(PathBuf, String)> {
    let mut found = entries(&UNREAD);
    found.extend(entries(&UNCHECKED));
    found.retain(|(path, _)| is_wanted(path));
    found
}

fn unchecked_so_far() -> Vec<String> {
    entries(&UNCHECKED)
        .into_iter()
        .filter(|(path, _)| is_wanted(path) && !is_in(&UNREAD, path))
        .map(|(path, reason)| format!("cannot check {}: {reason}", shown(&path)))
        .collect()
}

pub(crate) fn exclude(folder: &Path, base: &Path, globs: globset::GlobSet) {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    drop(
        EXCLUDED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(real(folder), (real(base), globs)),
    );
}

pub(crate) fn limit_to(files: &HashSet<PathBuf>) {
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = Some(files.clone());
}

fn is_wanted(path: &Path) -> bool {
    if !path.is_dir() {
        return true;
    }
    let selected = ONLY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_none_or(|only| {
            only.iter()
                .any(|picked| picked.starts_with(path) || path.starts_with(picked))
        });
    selected && !is_excluded(path)
}

fn is_excluded(path: &Path) -> bool {
    let configs = EXCLUDED.lock().unwrap_or_else(PoisonError::into_inner);
    if configs.is_empty() {
        return false;
    }
    let by_config = path
        .ancestors()
        .find_map(|folder| configs.get(folder))
        .is_some_and(|(base, globs)| {
            let rel = crate::engine::relative(base, path);
            globs.is_match(&rel) || globs.is_match(format!("{rel}/any-file-of-this-folder"))
        });
    drop(configs);
    by_config || is_in_raspignore(path)
}

fn is_in_raspignore(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join(".raspignore"))
        .filter(|rules| rules.is_file())
        .map(|rules| {
            let (rules, _) = ignore::gitignore::Gitignore::new(rules);
            let matched = rules.matched_path_or_any_parents(path, true);
            (!matched.is_none()).then(|| matched.is_ignore())
        })
        .find_map(std::convert::identity)
        .unwrap_or(false)
}

pub(crate) fn unread_message(path: &Path, reason: &str) -> String {
    format!("cannot read {}: {reason}; {}", shown(path), advice(path))
}

pub(crate) fn advice(path: &Path) -> &'static str {
    if path.is_dir() {
        "make the folder readable, or add it to .gitignore"
    } else {
        "make it readable, or exclude it"
    }
}

pub(crate) const WAITS_FILE: &str = "RASP_WAITS_FILE";

impl Skipped {
    pub(crate) fn waits(&self) -> bool {
        self.reason.starts_with("waiting for ")
    }
}

pub(crate) fn tell_that_it_waits() {
    if let Some(file) = std::env::var_os(WAITS_FILE) {
        drop(std::fs::write(file, "waits"));
    }
}

pub(crate) fn line(skipped: &[Skipped]) -> String {
    format!(
        "Skipped {}: {}",
        crate::style::plural(skipped.len(), "file"),
        by_reason(skipped)
    )
}

pub(crate) fn kind(reason: &str) -> &str {
    let reason = reason.strip_prefix("is ").unwrap_or(reason);
    let end = [" (", "; "]
        .iter()
        .filter_map(|sign| reason.find(sign))
        .min();
    end.and_then(|end| reason.get(..end)).unwrap_or(reason)
}

pub(crate) fn by_reason(skipped: &[Skipped]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in skipped {
        let reason = if file.said && !file.by_design {
            "named in a warning"
        } else {
            kind(&file.reason)
        };
        *counts.entry(reason).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(reason, count)| {
            let plural = if count > 1 && reason.ends_with(" file") {
                "s"
            } else {
                ""
            };
            format!("{count} {reason}{plural}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn unread_files() -> usize {
    UNREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .keys()
        .filter(|path| path.is_file())
        .count()
}

fn is_in(ledger: &Ledger, path: &Path) -> bool {
    ledger
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(path)
}

pub(crate) fn failures(tool: &str) -> Vec<crate::engine::ToolFailure> {
    let unchecked = unchecked_so_far();
    let unread = take_unread()
        .into_iter()
        .map(|(path, reason)| unread_message(&path, &reason));
    UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    let unread = unread
        .chain(unchecked)
        .map(|message| (Problem::Unread, message));
    let unsaved = std::mem::take(&mut *UNSAVED.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .map(|(path, reason)| {
            let message = format!("cannot write {}: {reason}", shown(&path));
            (Problem::Unsaved, message)
        });
    unread
        .chain(unsaved)
        .map(|(problem, message)| crate::engine::ToolFailure {
            tool: tool.to_owned(),
            problem,
            message,
        })
        .collect()
}

pub(crate) fn report(path: &Path, reason: &dyn std::fmt::Display) {
    if enter(&REPORTED, path, reason) {
        drop(writeln!(
            rasp_write::stderr().lock(),
            "warning: skipped {}: {reason}",
            shown(path)
        ));
    }
}

pub(crate) fn or_walk_error<T>(entry: Result<T, ignore::Error>) -> Option<T> {
    entry.map_err(|error| walk_error(&error)).ok()
}

pub(crate) fn walk_error(error: &ignore::Error) {
    ANY.store(true, Ordering::Relaxed);
    match error {
        ignore::Error::WithPath { path, err } => match err.io_error() {
            Some(error) => read_error(path, error),
            None => walk_warning(path, &reason(err)),
        },
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            walk_error(err);
        }
        ignore::Error::Partial(errors) => errors.iter().for_each(walk_error),
        ignore::Error::Loop { child, .. } => walk_warning(child, &"it is a symlink loop"),
        other => drop(writeln!(rasp_write::stderr().lock(), "warning: {other}")),
    }
}

fn walk_warning(path: &Path, reason: &dyn std::fmt::Display) {
    if enter(&WALK, path, reason) {
        drop(writeln!(
            rasp_write::stderr().lock(),
            "warning: {}: {reason}",
            shown(path)
        ));
    }
}

pub(crate) fn read_error(path: &Path, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::NotFound {
        unread(path, error);
    }
}

pub(crate) fn too_large(path: &Path, len: u64) -> bool {
    let large = len > MAX_BYTES;
    if large {
        report(
            path,
            &format!("{} MiB is over the {MAX_MIB} MiB limit", len.div_ceil(MIB)),
        );
    }
    large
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
