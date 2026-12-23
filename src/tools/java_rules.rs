use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use super::java::Engine;

const NAMED: usize = 12;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

static LEFT_OFF: LazyLock<Mutex<BTreeMap<PathBuf, &str>>> = LazyLock::new(Mutex::default);

pub(crate) fn left_off(path: &Path, what: &'static str) {
    _ = LEFT_OFF
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), what);
    let shown = crate::skipped::shown(path);
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!(
            "{shown}: {what} was left off, because the output never settles with it"
        ));
}

pub(crate) fn what_was_left_off(path: &Path) -> Option<&'static str> {
    let left_off = LEFT_OFF.lock().unwrap_or_else(PoisonError::into_inner);
    left_off.get(path).copied()
}

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn lacks(missing: &[String]) -> String {
    if missing.is_empty() {
        return "rasp cannot read this file".to_owned();
    }
    let named = missing.iter().take(NAMED).map(String::as_str);
    let named: Vec<&str> = named.collect();
    let more = match missing.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!(
        "rasp does not have these rules yet: {}{more}",
        named.join(", ")
    )
}

pub(crate) fn note(engine: Engine, name: &str, reason: &str) {
    let tool = match engine {
        Engine::Checkstyle => "checkstyle",
        Engine::Pmd => "pmd",
    };
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!("ran the official {tool} for {name}; {reason}"));
}
