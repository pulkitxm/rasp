use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use super::text::MARK;
use crate::diagnostic::{Diagnostic, Fix};
use crate::text::Text;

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
    rule: Text,
    start: (usize, usize),
    end: (usize, usize),
    message: Text,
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

impl Recorded {
    pub(crate) fn is_safely_repaired(&self) -> bool {
        self.detail.repairs.iter().any(|repair| repair.safe)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Unchecked {
    pub(crate) reason: String,
    pub(crate) failed: bool,
}

static UNCHECKED: Mutex<Vec<Unchecked>> = Mutex::new(Vec::new());
static WANTED: OnceLock<()> = OnceLock::new();
static RECORDED: Mutex<Vec<Recorded>> = Mutex::new(Vec::new());

pub(crate) fn want() {
    _ = WANTED.set(());
}

pub(crate) fn wanted() -> bool {
    WANTED.get().is_some()
}

pub(crate) fn take() -> Vec<Recorded> {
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

pub(crate) fn notes(notes: &[String]) {
    for note in notes {
        unchecked(note.clone(), false);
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

pub(crate) fn lose_repairs(found: &Key, now: &Diagnostic) {
    if !wanted() {
        return;
    }
    let mut recorded = RECORDED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(item) = recorded.iter_mut().find(|item| item.key == *found) {
        item.key = Key::of(now);
        item.detail.repairs.clear();
    }
}

#[cfg(feature = "python")]
struct Lines {
    text: String,
    mark: usize,
    starts: Vec<usize>,
}

#[cfg(feature = "python")]
impl Lines {
    fn new(text: String) -> Self {
        let mark = if text.starts_with(MARK) {
            MARK.len_utf8()
        } else {
            0
        };
        let starts = super::text::line_starts(&text);
        Self { text, mark, starts }
    }

    fn offset(&self, row: usize, column: usize) -> Option<usize> {
        let start = (*self.starts.get(row.checked_sub(1)?)?).max(self.mark);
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

#[cfg(feature = "python")]
static LINES: OnceLock<Option<Lines>> = OnceLock::new();

#[cfg(feature = "python")]
pub(crate) fn ruff(
    path: &Path,
    start: (usize, usize),
    end: (usize, usize),
    repair: Option<ruff::Repair<'_>>,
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
    let repair = repair.and_then(|repair| {
        let edits = repair.edits.into_iter().map(|edit| {
            Some(Fix {
                start: lines.offset(edit.start.line, edit.start.column)?,
                end: lines.offset(edit.end.line, edit.end.column)?,
                replacement: edit.text.to_owned(),
            })
        });
        Some(Repair {
            title: repair.title.map(Cow::into_owned),
            safe: repair.safe,
            edits: edits.collect::<Option<Vec<Fix>>>()?,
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

pub(crate) fn has_safe_repairs() -> bool {
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .flat_map(HashMap::values)
        .flatten()
        .flatten()
        .any(|repair| repair.safe)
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

#[cfg(all(test, feature = "python"))]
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
        let marked = Lines::new("\u{feff}ab\nc".to_owned());
        assert_eq!(marked.offset(1, 2), Some(4));
        assert_eq!(marked.offset(2, 1), Some(6));
    }
}
