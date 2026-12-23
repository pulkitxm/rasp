use std::ops::Range;
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::diagnostic::{Diagnostic, Fix};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Repair {
    pub(crate) title: Option<String>,
    pub(crate) safe: bool,
    pub(crate) edits: Vec<Fix>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Detail {
    pub(crate) range: Option<Range<usize>>,
    pub(crate) repairs: Vec<Repair>,
}

impl Detail {
    pub(crate) const fn at(range: Range<usize>) -> Self {
        Self {
            range: Some(range),
            repairs: Vec::new(),
        }
    }

    pub(crate) fn with_fix(mut self, edits: Vec<Fix>, safe: bool) -> Self {
        if !edits.is_empty() {
            self.repairs.push(Repair {
                title: None,
                safe,
                edits,
            });
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Key {
    rule: String,
    start: (usize, usize),
    end: (usize, usize),
    message: String,
}

impl Key {
    pub(crate) fn of(diagnostic: &Diagnostic) -> Self {
        Self {
            rule: diagnostic.rule.clone(),
            start: (diagnostic.line, diagnostic.column),
            end: (diagnostic.end_line, diagnostic.end_column),
            message: diagnostic.message.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recorded {
    pub(crate) key: Key,
    pub(crate) detail: Detail,
}

static WANTED: OnceLock<()> = OnceLock::new();
static RECORDED: Mutex<Vec<Recorded>> = Mutex::new(Vec::new());

pub(super) fn want() {
    _ = WANTED.set(());
}

pub(crate) fn wanted() -> bool {
    WANTED.get().is_some()
}

pub(super) fn take() -> Vec<Recorded> {
    std::mem::take(&mut *RECORDED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn record(diagnostic: &Diagnostic, detail: impl FnOnce() -> Detail) {
    if !wanted() {
        return;
    }
    let detail = detail();
    if detail == Detail::default() {
        return;
    }
    RECORDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Recorded {
            key: Key::of(diagnostic),
            detail,
        });
}

pub(crate) fn without_mark(text: &str, mut fixes: Vec<Fix>) -> Vec<Fix> {
    let mark = '\u{feff}'.len_utf8();
    if text.starts_with('\u{feff}') {
        for fix in &mut fixes {
            fix.start = fix.start.saturating_sub(mark);
            fix.end = fix.end.saturating_sub(mark);
        }
    }
    fixes
}

#[derive(Deserialize)]
struct RuffFix {
    applicability: String,
    message: Option<String>,
    edits: Vec<RuffEdit>,
}

#[derive(Deserialize)]
struct RuffEdit {
    content: String,
    location: RuffPlace,
    end_location: RuffPlace,
}

#[derive(Deserialize)]
struct RuffPlace {
    row: usize,
    column: usize,
}

pub(crate) fn python_offset(text: &str, row: usize, column: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut start = 0;
    for _ in 1..row {
        let at = start + memchr::memchr2(b'\n', b'\r', bytes.get(start..)?)?;
        let pair = bytes.get(at) == Some(&b'\r') && bytes.get(at + 1) == Some(&b'\n');
        start = at + 1 + usize::from(pair);
    }
    let line = text.get(start..)?;
    line.char_indices()
        .map(|(at, _)| at)
        .chain([line.len()])
        .nth(column.checked_sub(1)?)
        .map(|at| start + at)
}

pub(crate) fn ruff(
    path: &std::path::Path,
    start: (usize, usize),
    end: (usize, usize),
    fix: Option<&RawValue>,
) -> Detail {
    let Some(text) = held_text(path) else {
        return Detail::default();
    };
    let range = python_offset(&text, start.0, start.1)
        .zip(python_offset(&text, end.0, end.1))
        .map(|(start, end)| start..end.max(start));
    let repair = fix
        .and_then(|fix| serde_json::from_str::<RuffFix>(fix.get()).ok())
        .filter(|fix| matches!(fix.applicability.as_str(), "safe" | "unsafe"))
        .and_then(|fix| {
            let edits = fix
                .edits
                .into_iter()
                .map(|edit| {
                    Some(Fix {
                        start: python_offset(&text, edit.location.row, edit.location.column)?,
                        end: python_offset(&text, edit.end_location.row, edit.end_location.column)?,
                        replacement: edit.content,
                    })
                })
                .collect::<Option<Vec<Fix>>>()?;
            Some(Repair {
                title: fix.message,
                safe: fix.applicability == "safe",
                edits,
            })
        });
    Detail {
        range,
        repairs: repair.into_iter().collect(),
    }
}

fn held_text(path: &std::path::Path) -> Option<String> {
    String::from_utf8(rasp_write::held(path)?).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) offset: usize,
    pub(crate) length: usize,
    pub(crate) message: String,
    pub(crate) repairs: Vec<Repair>,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

pub(crate) fn see(seen: impl IntoIterator<Item = Seen>) {
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(seen);
}

pub(crate) fn script(offset: Option<usize>, length: usize, message: &str) -> Detail {
    let Some(offset) = offset else {
        return Detail::default();
    };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let repairs = seen
        .iter()
        .position(|item| item.offset == offset && item.length == length && item.message == message)
        .map_or_default(|at| seen.swap_remove(at).repairs);
    drop(seen);
    Detail {
        range: Some(offset..offset + length),
        repairs,
    }
}

#[cfg(test)]
mod tests {
    use super::python_offset;

    #[test]
    fn python_positions_follow_every_newline_and_count_characters() {
        let text = "a\r\nb\u{1f600}c\rd\ne";
        assert_eq!(python_offset(text, 1, 1), Some(0));
        assert_eq!(python_offset(text, 2, 3), Some(8));
        assert_eq!(python_offset(text, 3, 1), Some(10));
        assert_eq!(python_offset(text, 4, 2), Some(13));
        assert_eq!(python_offset(text, 4, 3), None);
        assert_eq!(python_offset(text, 5, 1), None);
    }
}
