use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::path::Path;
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Unchecked {
    pub(crate) reason: String,
    pub(crate) failed: bool,
}

static UNCHECKED: Mutex<Vec<Unchecked>> = Mutex::new(Vec::new());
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

pub(super) fn take_unchecked() -> Vec<Unchecked> {
    std::mem::take(&mut *UNCHECKED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn unchecked(reason: String, failed: bool) {
    if wanted() {
        UNCHECKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Unchecked { reason, failed });
    }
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

struct Lines {
    text: String,
    starts: Vec<usize>,
}

impl Lines {
    fn new(text: String) -> Self {
        let bytes = text.as_bytes();
        let breaks = memchr::memchr2_iter(b'\n', b'\r', bytes)
            .filter(|at| bytes.get(*at) == Some(&b'\n') || bytes.get(at + 1) != Some(&b'\n'))
            .map(|at| at + 1);
        let starts = std::iter::once(0).chain(breaks).collect();
        Self { text, starts }
    }

    fn offset(&self, row: usize, column: usize) -> Option<usize> {
        let start = *self.starts.get(row.checked_sub(1)?)?;
        let end = self.starts.get(row).copied().unwrap_or(self.text.len());
        let line = self.text.get(start..end)?;
        let wanted = column.checked_sub(1)?;
        if line.is_ascii() {
            return (wanted <= line.len()).then_some(start + wanted);
        }
        line.char_indices()
            .map(|(at, _)| at)
            .chain([line.len()])
            .nth(wanted)
            .map(|at| start + at)
    }
}

static LINES: OnceLock<Option<Lines>> = OnceLock::new();

pub(crate) fn ruff(
    path: &Path,
    start: (usize, usize),
    end: (usize, usize),
    fix: Option<&RawValue>,
) -> Detail {
    if !rasp_write::is_held(path) {
        return Detail::default();
    }
    let lines = LINES.get_or_init(|| {
        let text = rasp_write::held(path)?;
        String::from_utf8(text).ok().map(Lines::new)
    });
    let Some(lines) = lines else {
        return Detail::default();
    };
    let range = lines
        .offset(start.0, start.1)
        .zip(lines.offset(end.0, end.1))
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
                        start: lines.offset(edit.location.row, edit.location.column)?,
                        end: lines.offset(edit.end_location.row, edit.end_location.column)?,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) offset: usize,
    pub(crate) length: usize,
    pub(crate) message: String,
    pub(crate) repairs: Vec<Repair>,
}

type Place = (usize, usize, String);

static SEEN: Mutex<Option<HashMap<Place, VecDeque<Vec<Repair>>>>> = Mutex::new(None);

pub(crate) fn see(seen: impl IntoIterator<Item = Seen>) {
    let mut kept = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let places = kept.get_or_insert_default();
    for item in seen {
        places
            .entry((item.offset, item.length, item.message))
            .or_default()
            .push_back(item.repairs);
    }
    drop(kept);
}

pub(crate) fn script(offset: Option<usize>, length: usize, message: &str) -> Detail {
    let Some(offset) = offset else {
        return Detail::default();
    };
    let repairs = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
        .and_then(|seen| seen.get_mut(&(offset, length, message.to_owned())))
        .and_then(VecDeque::pop_front)
        .unwrap_or_default();
    Detail {
        range: Some(offset..offset + length),
        repairs,
    }
}

#[cfg(test)]
mod tests {
    use super::Lines;

    #[test]
    fn python_positions_follow_every_newline_and_count_characters() {
        let lines = Lines::new("a\r\nb\u{1f600}c\rd\ne".to_owned());
        assert_eq!(lines.offset(1, 1), Some(0));
        assert_eq!(lines.offset(2, 3), Some(8));
        assert_eq!(lines.offset(3, 1), Some(10));
        assert_eq!(lines.offset(4, 2), Some(13));
        assert_eq!(lines.offset(4, 3), None);
        assert_eq!(lines.offset(5, 1), None);
    }
}
