use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

const MIB: u64 = 1024 * 1024;
const MAX_MIB: u64 = 10;
pub(crate) const MAX_BYTES: u64 = MAX_MIB * MIB;

type Ledger = Mutex<BTreeMap<PathBuf, String>>;

static REPORTED: Ledger = Mutex::new(BTreeMap::new());
static UNREAD: Ledger = Mutex::new(BTreeMap::new());
static ASKED: Ledger = Mutex::new(BTreeMap::new());
static EXCLUDED: Mutex<BTreeMap<PathBuf, globset::GlobSet>> = Mutex::new(BTreeMap::new());
static RULES: Mutex<BTreeMap<PathBuf, Option<Arc<ignore::gitignore::Gitignore>>>> =
    Mutex::new(BTreeMap::new());
static ONLY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Skipped {
    pub(crate) path: String,
    pub(crate) reason: String,
    #[serde(skip)]
    pub(crate) said: bool,
    #[serde(skip)]
    pub(crate) was_named: bool,
}

impl Skipped {
    pub(crate) fn new(path: &str, reason: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            reason: reason.into(),
            said: false,
            was_named: false,
        }
    }
}

fn enter(ledger: &Ledger, path: &Path, reason: &dyn std::fmt::Display) -> bool {
    let mut entries = ledger.lock().unwrap_or_else(PoisonError::into_inner);
    let known = entries.len();
    _ = entries
        .entry(path.to_path_buf())
        .or_insert_with(|| reason.to_string());
    entries.len() > known
}

pub(crate) fn reported(root: &Path) -> Vec<Skipped> {
    crate::left_out::note_what_ruff_passed_over();
    [(&REPORTED, true), (&ASKED, false)]
        .into_iter()
        .flat_map(|(ledger, said)| {
            ledger
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .map(|(path, reason)| Skipped {
                    path: crate::engine::relative(root, path),
                    reason: reason.clone(),
                    said,
                    was_named: !said,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) const NO_LINTER: &str = "has no linter in rasp";
pub(crate) const BROKEN_LINK: &str = "broken link";
pub(crate) const HIDDEN_FILE: &str = "hidden file";
pub(crate) const HIDDEN_FOLDER: &str = "hidden folder";
pub(crate) const LEFT_OUT_BY_RUFF: &str = "is left out by the settings of ruff";
pub(crate) const EXCLUDED_FILE: &str = "is left out by `files.exclude`";
pub(crate) const EXCLUDED_FOLDER: &str = "is a folder left out by `files.exclude`";
pub(crate) const EXCLUDED_PYTHON: &str =
    "is a folder whose Python files are left out by `files.exclude`";

pub(crate) fn of_linted(skipped: &[Skipped], is_selected: impl Fn(&str) -> bool) -> usize {
    skipped
        .iter()
        .filter(|file| !file.was_named && is_selected(&file.path))
        .count()
}

pub(crate) fn is_broken_link(path: &Path) -> bool {
    path.is_symlink()
        && path
            .metadata()
            .is_err_and(|error| error.kind() != std::io::ErrorKind::PermissionDenied)
}

pub(crate) fn asked(path: &Path, reason: &str) {
    _ = enter(&ASKED, path, &reason);
}

pub(crate) fn start_afresh() {
    crate::left_out::start_afresh();
    RULES.lock().unwrap_or_else(PoisonError::into_inner).clear();
    for ledger in [&REPORTED, &UNREAD, &ASKED] {
        ledger
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = None;
    EXCLUDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

pub(crate) fn unread(path: &Path, error: &std::io::Error) {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        _ = enter(&UNREAD, path, &"permission denied");
    } else if error.kind() == std::io::ErrorKind::InvalidData {
        _ = enter(&UNREAD, path, &"it is not UTF-8 text");
    } else if is_broken_link(path) {
        _ = enter(&UNREAD, path, &"it is a broken link");
    } else {
        _ = enter(&UNREAD, path, error);
    }
}

const BROKEN: &str = "syntax error: ";
const WRONG: &str = "wrong setting: ";

pub(crate) fn wrong(path: &Path, reason: &str) {
    _ = enter(&UNREAD, path, &format_args!("{WRONG}{reason}"));
}

pub(crate) fn unparsed(path: &Path, reason: &str) {
    _ = enter(&UNREAD, path, &format_args!("{BROKEN}{reason}"));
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
    UNREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(path, _)| is_wanted(path))
        .map(|(path, reason)| unread_message(path, reason))
        .collect()
}

pub(crate) fn all_unread() -> BTreeSet<PathBuf> {
    let unread = UNREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let reported = REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    unread
        .into_keys()
        .filter(|path| !path.is_dir() || is_wanted(path))
        .chain(reported.into_keys().filter(|path| !path.is_dir()))
        .collect()
}

pub(crate) fn forget_excluded_files() {
    UNREAD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|path, _| path.is_dir() || !is_excluded(path));
}

pub(crate) fn exclude(root: &Path, globs: globset::GlobSet) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    drop(
        EXCLUDED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(root, globs),
    );
}

pub(crate) fn limit_to(files: &HashSet<PathBuf>) {
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = Some(files.clone());
}

pub(crate) fn is_limited() -> bool {
    ONLY.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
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
                .any(|chosen| chosen.starts_with(path) || path.starts_with(chosen))
        });
    selected && !is_excluded(path)
}

pub(crate) fn passed_over_by_ruff(path: &Path) -> &'static str {
    if is_in_raspignore(path) {
        "is listed in .raspignore"
    } else if is_excluded(path) {
        EXCLUDED_FILE
    } else {
        LEFT_OUT_BY_RUFF
    }
}

pub(crate) fn is_excluded(path: &Path) -> bool {
    let configs = EXCLUDED.lock().unwrap_or_else(PoisonError::into_inner);
    if configs.is_empty() {
        return false;
    }
    let by_config = configs
        .iter()
        .filter(|(root, _)| path.starts_with(root))
        .any(|(root, globs)| {
            let rel = crate::engine::relative(root, path);
            let above = path.parent().filter(|dir| dir.starts_with(root));
            globs.is_match(&rel)
                || above.is_some_and(|dir| {
                    crate::config::covers_folder(globs, &crate::engine::relative(root, dir))
                })
                || (path.is_dir() && crate::config::covers_folder(globs, &rel))
        });
    drop(configs);
    by_config || is_in_raspignore(path)
}

fn rules_of(dir: &Path) -> Option<Arc<ignore::gitignore::Gitignore>> {
    let mut known = RULES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(rules) = known.get(dir) {
        return rules.clone();
    }
    let file = dir.join(".raspignore");
    let rules = file
        .is_file()
        .then(|| Arc::new(ignore::gitignore::Gitignore::new(file).0));
    drop(known.insert(dir.to_path_buf(), rules.clone()));
    rules
}

fn is_in_raspignore(path: &Path) -> bool {
    let is_dir = path.is_dir();
    path.ancestors()
        .skip(1)
        .filter_map(rules_of)
        .map(|rules| {
            let matched = rules.matched_path_or_any_parents(path, is_dir);
            (!matched.is_none()).then(|| matched.is_ignore())
        })
        .find_map(std::convert::identity)
        .unwrap_or(false)
}

pub(crate) fn unread_message(path: &Path, reason: &str) -> String {
    let name = shown(path);
    reason.strip_prefix(WRONG).map_or_else(
        || unread_as(&name, path, reason),
        |error| format!("{name}: {error}"),
    )
}

pub(crate) fn unread_as(name: &str, path: &Path, reason: &str) -> String {
    if let Some(error) = reason.strip_prefix(WRONG) {
        return error.to_owned();
    }
    let Some(error) = reason.strip_prefix(BROKEN) else {
        return format!("cannot read {name}: {reason}; {}", advice(path));
    };
    if path.ends_with(".raspignore") {
        return format!("cannot parse {name}: {error}; fix it");
    }
    format!("cannot parse {name}: {error}; fix it, or add it to `files.exclude` in rasp.toml")
}

pub(crate) fn advice(path: &Path) -> &'static str {
    if path.is_dir() {
        "make the folder readable, or add it to .gitignore"
    } else {
        "make it readable, or add it to `files.exclude` in rasp.toml"
    }
}

pub(crate) const WITHOUT_RUNTIME: &str = "not linted without its runtime";
pub(crate) const WAITS_FILE: &str = "RASP_WAITS_FILE";

impl Skipped {
    pub(crate) fn waits(&self) -> bool {
        self.reason.starts_with("waiting for ") || self.reason == WITHOUT_RUNTIME
    }
}

pub(crate) fn tell_that_it_waits() {
    if let Some(file) = std::env::var_os(WAITS_FILE) {
        drop(std::fs::write(file, "waits"));
    }
}

pub(crate) fn line(skipped: &[Skipped]) -> String {
    format!("Skipped {}: {}", count(skipped), by_reason(skipped))
}

pub(crate) fn count(skipped: &[Skipped]) -> String {
    let folders = skipped
        .iter()
        .filter(|entry| {
            [EXCLUDED_FOLDER, EXCLUDED_PYTHON, HIDDEN_FOLDER].contains(&entry.reason.as_str())
        })
        .count();
    let files = skipped.len() - folders;
    let said: Vec<String> = [(files, "file"), (folders, "folder")]
        .into_iter()
        .filter(|(number, _)| *number > 0)
        .map(|(number, noun)| crate::style::plural(number, noun))
        .collect();
    said.join(" and ")
}

pub(crate) fn kind(reason: &str) -> &str {
    let end = [" (", " at line "]
        .iter()
        .filter_map(|sign| reason.find(sign))
        .min();
    end.and_then(|end| reason.get(..end)).unwrap_or(reason)
}

pub(crate) fn by_reason(skipped: &[Skipped]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in skipped {
        let reason = if file.said {
            "named in a warning"
        } else {
            let reason = match (file.reason.as_str(), file.reason.strip_prefix("is ")) {
                (NO_LINTER, _) => "without a linter in rasp",
                (EXCLUDED_FOLDER, _) => "left out by `files.exclude`",
                (EXCLUDED_PYTHON, _) => "with Python files left out by `files.exclude`",
                (whole, reason) => reason.unwrap_or(whole),
            };
            kind(reason).split("; ").next().unwrap_or(reason)
        };
        *counts.entry(reason).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(reason, count)| {
            let is_noun = matches!(
                reason,
                "lock file" | BROKEN_LINK | HIDDEN_FILE | HIDDEN_FOLDER
            );
            let plural = if count > 1 && is_noun { "s" } else { "" };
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

pub(crate) fn failures(tool: &str) -> Vec<crate::engine::ToolFailure> {
    take_unread()
        .into_iter()
        .map(|(path, reason)| crate::engine::ToolFailure {
            tool: tool.to_owned(),
            problem: crate::engine::Problem::Unread,
            message: unread_message(&path, &reason),
        })
        .collect()
}

pub(crate) fn report(path: &Path, reason: &dyn std::fmt::Display) {
    if enter(&REPORTED, path, reason) {
        drop(writeln!(
            std::io::stderr().lock(),
            "warning: skipped {}: {reason}",
            shown(path)
        ));
    }
}

pub(crate) fn walk_error(error: &ignore::Error) {
    match error {
        ignore::Error::WithPath { path, err } => match err.io_error() {
            Some(error) => read_error(path, error),
            None => report(path, &reason(err)),
        },
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            walk_error(err);
        }
        ignore::Error::Partial(errors) => errors.iter().for_each(walk_error),
        ignore::Error::Loop { child, .. } => report(child, &"it is a symlink loop"),
        other => drop(writeln!(std::io::stderr().lock(), "warning: {other}")),
    }
}

pub(crate) fn place(error: &ignore::Error) -> Option<(&Path, String)> {
    match error {
        ignore::Error::WithPath { path, err } => Some((path, reason(err))),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            place(err)
        }
        ignore::Error::Loop { child, .. } => Some((child, "it is a symlink loop".to_owned())),
        _ => None,
    }
}

pub(crate) fn bad_pattern(error: &ignore::Error) {
    match error {
        ignore::Error::Partial(errors) => errors.iter().for_each(bad_pattern),
        ignore::Error::WithPath { path, err } if path.ends_with(".raspignore") => {
            unparsed(path, &err.to_string());
        }
        _ => {}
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
        ignore::Error::Io(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            "permission denied".to_owned()
        }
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
