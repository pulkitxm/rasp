use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use super::java::Engine;

const NAMED: usize = 12;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn note(engine: Engine, name: &str, missing: &[String]) {
    let tool = match engine {
        Engine::Checkstyle => "checkstyle",
        Engine::Pmd => "pmd",
    };
    let reason = if missing.is_empty() {
        "rasp cannot read this file".to_owned()
    } else {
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
    };
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!("ran the official {tool} for {name}; {reason}"));
}
