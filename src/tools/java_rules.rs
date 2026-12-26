use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use super::java::Engine;

const NAMED: usize = 12;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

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
    warn(format!("ran the official {tool} for {name}; {reason}"));
}

pub(crate) fn warn(warning: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(warning);
}
