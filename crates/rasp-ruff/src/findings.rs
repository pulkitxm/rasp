use std::borrow::Cow;
use std::sync::Arc;

use ruff_db::diagnostic::{Diagnostic, FileResolver, Severity};
use ruff_diagnostics::{Applicability, Fix};
use ruff_linter::message::RenderContext;
use ruff_linter::settings::types::PreviewMode;
use ruff_notebook::NotebookIndex;
use ruff_source_file::{LineColumn, SourceCode};
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl From<LineColumn> for Position {
    fn from(at: LineColumn) -> Self {
        Self {
            line: at.line.get(),
            column: at.column.get(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement<'a> {
    pub start: Position,
    pub end: Position,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repair<'a> {
    pub title: Option<Cow<'a, str>>,
    pub safe: bool,
    pub edits: Vec<Replacement<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding<'a> {
    pub code: Option<&'a str>,
    pub path: Option<&'a str>,
    pub start: Option<Position>,
    pub end: Option<Position>,
    pub message: Cow<'a, str>,
    pub fix: Option<Applicability>,
    pub repair: Option<Repair<'a>>,
}

#[derive(Debug)]
pub struct Findings {
    pub files: Vec<Packed>,
    pub applied: Applicability,
}

#[derive(Debug, Clone, PartialEq, Eq, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub struct Packed {
    bytes: Arc<[u8]>,
    count: u32,
    fixable: bool,
}

const FIXABLE: u8 = 1;
const PLACED: u8 = 2;
const REPAIRED: u8 = 4;
const SAFE: u8 = 8;
const UNSAFE: u8 = 16;

const NOTHING: usize = 0;
const WHOLE: usize = 1;
const VARIED: usize = 2;
const KNOWN: usize = 3;

#[derive(Clone, Copy)]
enum Column {
    Message,
    Title,
}

struct Shared {
    start: usize,
    end: usize,
}

impl Shared {
    fn of(one: &str, other: &str) -> Self {
        let length = |alike: &mut dyn Iterator<Item = (char, char)>| {
            alike
                .take_while(|(one, other)| one == other)
                .map(|(one, _)| one.len_utf8())
                .sum()
        };
        let start = length(&mut one.chars().zip(other.chars()));
        let (one, other) = (&one[start..], &other[start..]);
        let end = length(&mut one.chars().rev().zip(other.chars().rev()));
        Self { start, end }
    }
}

#[derive(Default)]
struct Packer {
    bytes: Vec<u8>,
    known: FxHashMap<String, usize>,
    last: [String; 2],
    count: u32,
    fixable: bool,
}

impl Packer {
    fn number(&mut self, mut number: usize) {
        while number > 0x7F {
            self.bytes.push(0x80 | (number & 0x7F) as u8);
            number >>= 7;
        }
        self.bytes.push(number as u8);
    }

    fn position(&mut self, at: Position) {
        self.number(at.line);
        self.number(at.column);
    }

    fn text(&mut self, text: Option<String>) {
        let Some(text) = text else {
            return self.number(NOTHING);
        };
        if let Some(known) = self.known.get(&text) {
            return self.number(known + KNOWN);
        }
        self.number(WHOLE);
        self.written(&text);
        self.known.insert(text, self.known.len());
    }

    fn written(&mut self, text: &str) {
        self.number(text.len());
        self.bytes.extend_from_slice(text.as_bytes());
    }

    fn varied(&mut self, column: Column, text: Option<String>) {
        let Some(text) = text else {
            return self.number(NOTHING);
        };
        let shared = Shared::of(&self.last[column as usize], &text);
        let own = text.len() - shared.start - shared.end;
        if own * 2 > text.len() || self.known.contains_key(&text) {
            self.text(Some(text.clone()));
        } else {
            self.number(VARIED);
            self.number(shared.start);
            self.number(shared.end);
            self.written(&text[shared.start..shared.start + own]);
        }
        self.last[column as usize] = text;
    }

    fn done(self) -> Packed {
        Packed {
            bytes: self.bytes.into(),
            count: self.count,
            fixable: self.fixable,
        }
    }
}

struct Unpacker<'a> {
    bytes: &'a [u8],
    known: Vec<&'a str>,
    last: [String; 2],
}

impl<'a> Unpacker<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            known: Vec::new(),
            last: [String::new(), String::new()],
        }
    }

    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*first)
    }

    fn number(&mut self) -> Option<usize> {
        let mut number = 0;
        for shift in (0..usize::BITS).step_by(7) {
            let byte = self.byte()?;
            number |= usize::from(byte & 0x7F) << shift;
            if byte <= 0x7F {
                return Some(number);
            }
        }
        None
    }

    fn position(&mut self) -> Option<Position> {
        Some(Position {
            line: self.number()?,
            column: self.number()?,
        })
    }

    fn written(&mut self) -> Option<&'a str> {
        let length = self.number()?;
        let (text, rest) = self.bytes.split_at_checked(length)?;
        self.bytes = rest;
        std::str::from_utf8(text).ok()
    }

    fn told(&mut self, sign: usize) -> Option<Option<&'a str>> {
        match sign {
            NOTHING => Some(None),
            WHOLE => {
                let text = self.written()?;
                self.known.push(text);
                Some(Some(text))
            }
            known => {
                let known = known.checked_sub(KNOWN)?;
                self.known.get(known).copied().map(Some)
            }
        }
    }

    fn text(&mut self) -> Option<Option<&'a str>> {
        let sign = self.number()?;
        self.told(sign)
    }

    fn varied(&mut self, column: Column) -> Option<Option<Cow<'a, str>>> {
        let sign = self.number()?;
        if sign != VARIED {
            let text = self.told(sign)?;
            if let Some(text) = text {
                text.clone_into(&mut self.last[column as usize]);
            }
            return Some(text.map(Cow::Borrowed));
        }
        let (start, end) = (self.number()?, self.number()?);
        let own = self.written()?;
        let last = &mut self.last[column as usize];
        let text = [
            last.get(..start)?,
            own,
            last.get(last.len().checked_sub(end)?..)?,
        ]
        .concat();
        last.clone_from(&text);
        Some(Some(Cow::Owned(text)))
    }

    fn finding(&mut self) -> Option<Finding<'a>> {
        let signs = self.byte()?;
        let code = self.text()?;
        let path = self.text()?;
        let message = self.varied(Column::Message)??;
        let place = if signs & PLACED == 0 {
            None
        } else {
            Some((self.position()?, self.position()?))
        };
        let repair = if signs & REPAIRED == 0 {
            None
        } else {
            let title = self.varied(Column::Title)?;
            let count = self.number()?;
            let edits = (0..count).map(|_| {
                Some(Replacement {
                    start: self.position()?,
                    end: self.position()?,
                    text: self.text()??,
                })
            });
            Some(Repair {
                title,
                safe: signs & SAFE != 0,
                edits: edits.collect::<Option<_>>()?,
            })
        };
        Some(Finding {
            code,
            path,
            start: place.map(|(start, _)| start),
            end: place.map(|(_, end)| end),
            message,
            fix: applicability(signs),
            repair,
        })
    }
}

const fn applicability(signs: u8) -> Option<Applicability> {
    if signs & FIXABLE == 0 {
        None
    } else if signs & SAFE != 0 {
        Some(Applicability::Safe)
    } else if signs & UNSAFE != 0 {
        Some(Applicability::Unsafe)
    } else {
        Some(Applicability::DisplayOnly)
    }
}

impl<'a> Iterator for Unpacker<'a> {
    type Item = Finding<'a>;

    fn next(&mut self) -> Option<Finding<'a>> {
        self.finding()
    }
}

impl Packed {
    pub fn findings(&self) -> impl Iterator<Item = Finding<'_>> {
        Unpacker::new(&self.bytes)
    }

    pub fn path(&self) -> Option<&str> {
        let mut read = Unpacker::new(&self.bytes);
        _ = read.byte()?;
        _ = read.text()?;
        read.text()?
    }

    pub fn count(&self) -> usize {
        self.count as usize
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub(crate) fn has_fixable(&self) -> bool {
        self.fixable
    }
}

pub(crate) fn is_plain(diagnostic: &Diagnostic) -> bool {
    diagnostic.severity() != Severity::Fatal
        && !diagnostic.is_invalid_syntax()
        && diagnostic.name() != "io-error"
}

pub(crate) fn pack<'a>(
    found: impl IntoIterator<Item = &'a Diagnostic>,
    notebook_indexes: &FxHashMap<String, NotebookIndex>,
    preview: PreviewMode,
) -> Packed {
    let context = RenderContext::new(notebook_indexes);
    let mut packer = Packer::default();
    let mut found: Vec<&Diagnostic> = found.into_iter().collect();
    found.sort_by(|one, other| {
        let [one, other] = [one, other].map(|item| item.rendering_sort_key(&context));
        one.cmp(&other)
    });
    for diagnostic in found {
        add(&mut packer, diagnostic, &context, preview);
    }
    packer.done()
}

fn add_repair(
    packer: &mut Packer,
    diagnostic: &Diagnostic,
    fix: &Fix,
    source: &SourceCode<'_, '_>,
) {
    packer.varied(
        Column::Title,
        diagnostic.first_help_text().map(str::to_owned),
    );
    packer.number(fix.edits().len());
    for edit in fix.edits() {
        packer.position(source.line_column(edit.start()).into());
        packer.position(source.line_column(edit.end()).into());
        packer.text(Some(edit.content().unwrap_or_default().to_owned()));
    }
}

fn add(
    packer: &mut Packer,
    diagnostic: &Diagnostic,
    context: &RenderContext<'_>,
    preview: PreviewMode,
) {
    let span = diagnostic.primary_span();
    let file = span.as_ref().and_then(|span| span.as_ruff_file());
    let index = span
        .as_ref()
        .and_then(|span| context.notebook_index(span.file()));
    let place = file.zip(diagnostic.range()).map(|(file, range)| {
        let source = file.to_source_code();
        let mut start = source.line_column(range.start());
        let mut end = source.line_column(range.end());
        if let Some(index) = &index {
            start = index.translate_line_column(&start);
            end = index.translate_line_column(&end);
        }
        [start.into(), end.into()]
    });
    let code = if preview.is_enabled() {
        diagnostic
            .secondary_code()
            .map(|code| code.as_str().to_owned())
    } else {
        Some(diagnostic.secondary_code_or_id().to_owned())
    };
    let fix = diagnostic.fix();
    let repair = fix
        .filter(|fix| fix.applicability() != Applicability::DisplayOnly && index.is_none())
        .zip(file);
    let applies = |wanted| fix.is_some_and(|fix| fix.applicability() == wanted);
    packer.fixable |= fix.is_some();
    packer.count += 1;
    packer.bytes.push(
        (u8::from(fix.is_some()) * FIXABLE)
            | (u8::from(place.is_some()) * PLACED)
            | (u8::from(repair.is_some()) * REPAIRED)
            | (u8::from(applies(Applicability::Safe)) * SAFE)
            | (u8::from(applies(Applicability::Unsafe)) * UNSAFE),
    );
    packer.text(code);
    packer.text(file.map(|file| file.name().to_owned()));
    packer.varied(
        Column::Message,
        Some(diagnostic.concise_message().to_string()),
    );
    for at in place.into_iter().flatten() {
        packer.position(at);
    }
    if let Some((fix, file)) = repair {
        add_repair(packer, diagnostic, fix, &file.to_source_code());
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{Column, Packer, Position, Unpacker};

    #[test]
    fn a_text_is_written_once_and_numbers_of_any_size_are_read_again() {
        let numbers = [0, 1, 127, 128, 16_383, 16_384, usize::MAX];
        let texts = [
            Some("a"),
            None,
            Some(""),
            Some("a"),
            Some("\u{e9}"),
            Some(""),
        ];
        let mut packer = Packer::default();
        for text in texts {
            packer.text(text.map(str::to_owned));
        }
        let size = packer.bytes.len();
        packer.text(Some("a".to_owned()));
        assert_eq!(packer.bytes.len(), size + 1);
        for line in numbers {
            packer.position(Position { line, column: 7 });
        }
        let packed = packer.done();
        let mut read = Unpacker::new(&packed.bytes);
        for text in texts {
            assert_eq!(read.text(), Some(text));
        }
        assert_eq!(read.text(), Some(Some("a")));
        for line in numbers {
            assert_eq!(read.position(), Some(Position { line, column: 7 }));
        }
        assert_eq!(read.byte(), None);
        assert_eq!(read.finding(), None);
    }

    #[test]
    fn a_text_like_the_last_one_is_written_as_what_differs() {
        let texts = [
            Some("`one` is not used"),
            Some("`two` is not used"),
            Some("`tw\u{e9}` is not used"),
            Some("`tw\u{e8}` is not used"),
            None,
            Some("`tw\u{e8}` is not used"),
            Some("something else"),
            Some("`one` is not used"),
            Some("aa"),
            Some("aaa"),
            Some("a"),
            Some(""),
        ];
        let mut packer = Packer::default();
        let mut sizes = Vec::new();
        for text in texts {
            let before = packer.bytes.len();
            packer.varied(Column::Message, text.map(str::to_owned));
            packer.varied(Column::Title, Some("the same".to_owned()));
            sizes.push(packer.bytes.len() - before);
        }
        assert!(sizes[1..4].iter().all(|size| *size < 10), "{sizes:?}");
        let packed = packer.done();
        let mut read = Unpacker::new(&packed.bytes);
        for text in texts {
            assert_eq!(read.varied(Column::Message), Some(text.map(Cow::Borrowed)));
            assert_eq!(
                read.varied(Column::Title),
                Some(Some(Cow::Borrowed("the same")))
            );
        }
        assert!(read.bytes.is_empty());
        let bytes = [2, 1, 0, 0];
        assert_eq!(Unpacker::new(&bytes).varied(Column::Title), None);
    }

    #[test]
    fn bytes_that_end_early_give_no_finding() {
        let bytes = [0, 1, 200, 1, b'a'];
        for end in 0..=bytes.len() {
            let mut read = Unpacker::new(&bytes[..end]);
            assert_eq!(read.next(), None, "{end}");
        }
    }
}
