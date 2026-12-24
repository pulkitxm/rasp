use std::cell::Cell;
use std::ops::Range;
use std::time::{Duration, Instant};

use lsp_types::{Position, PositionEncodingKind, TextDocumentContentChangeEvent, TextEdit};
use similar::{Algorithm, DiffOp};

use crate::diagnostic::Fix;

const LONGEST_DIFF: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

impl Encoding {
    pub(super) fn negotiate(offered: &[&str]) -> Self {
        [Self::Utf8, Self::Utf16, Self::Utf32]
            .into_iter()
            .find(|encoding| offered.contains(&encoding.kind().as_str()))
            .unwrap_or(Self::Utf16)
    }

    pub(super) const fn kind(self) -> PositionEncodingKind {
        match self {
            Self::Utf8 => PositionEncodingKind::UTF8,
            Self::Utf16 => PositionEncodingKind::UTF16,
            Self::Utf32 => PositionEncodingKind::UTF32,
        }
    }

    const fn width(self, c: char) -> usize {
        match self {
            Self::Utf8 => c.len_utf8(),
            Self::Utf16 => c.len_utf16(),
            Self::Utf32 => 1,
        }
    }

    fn measure(self, text: &str) -> usize {
        if self == Self::Utf8 || text.is_ascii() {
            text.len()
        } else {
            text.chars().map(|c| self.width(c)).sum()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Breaks {
    Newlines,
    Returns,
}

impl Breaks {
    fn starts(self, text: &str) -> Vec<usize> {
        let starts = match self {
            Self::Newlines => memchr::memchr_iter(b'\n', text.as_bytes())
                .map(|at| at + 1)
                .collect(),
            Self::Returns => line_starts(text).split_off(1),
        };
        std::iter::once(0).chain(starts).collect()
    }
}

#[derive(Debug)]
pub(super) struct Places<'t> {
    body: &'t str,
    base: usize,
    lines: Vec<usize>,
}

impl<'t> Places<'t> {
    pub(super) fn new(text: &'t Text, breaks: Breaks) -> Self {
        Self {
            body: text.body(),
            base: text.base(),
            lines: breaks.starts(text.body()),
        }
    }

    pub(super) fn offset(&self, line: usize, column: usize) -> usize {
        let start = self
            .lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(self.body.len());
        let end = self.lines.get(line.max(1)).copied();
        let line = self
            .body
            .get(start..end.unwrap_or(self.body.len()))
            .unwrap_or_default();
        let line = line.trim_end_matches(['\r', '\n']);
        let at = line
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(line.len(), |(at, _)| at);
        self.base + start + at
    }
}

#[derive(Debug, Clone, Copy)]
struct Measured {
    encoding: Encoding,
    start: usize,
    offset: usize,
    width: usize,
}

#[derive(Debug, Clone)]
pub(super) struct Text {
    content: String,
    lines: Vec<usize>,
    last: Cell<Option<Measured>>,
}

pub(super) const MARK: char = '\u{feff}';

impl Text {
    pub(super) fn new(content: String) -> Self {
        let lines = line_starts(&content);
        Self {
            content,
            lines,
            last: Cell::new(None),
        }
    }

    pub(super) fn base(&self) -> usize {
        if self.content.starts_with(MARK) {
            MARK.len_utf8()
        } else {
            0
        }
    }

    pub(super) fn whole(&self) -> &str {
        &self.content
    }

    pub(super) fn body(&self) -> &str {
        self.content.strip_prefix(MARK).unwrap_or(&self.content)
    }

    fn line_range(&self, line: usize) -> Option<Range<usize>> {
        let start = *self.lines.get(line)?;
        let next = self.lines.get(line + 1).copied();
        let end = next.unwrap_or(self.content.len());
        let text = self.content.get(start..end)?;
        let bare = match next {
            None => text,
            Some(_) => text
                .strip_suffix("\r\n")
                .or_else(|| text.strip_suffix('\n'))
                .or_else(|| text.strip_suffix('\r'))
                .unwrap_or(text),
        };
        Some(start..start + bare.len())
    }

    pub(super) fn offset(&self, position: Position, encoding: Encoding) -> usize {
        let Some(range) = usize::try_from(position.line)
            .ok()
            .and_then(|line| self.line_range(line))
        else {
            return self.content.len();
        };
        let line = self.content.get(range.clone()).unwrap_or_default();
        let wanted = usize::try_from(position.character).unwrap_or(usize::MAX);
        if line.is_ascii() {
            return range.start + wanted.min(line.len());
        }
        let mut seen = 0;
        for (at, c) in line.char_indices() {
            let width = encoding.width(c);
            if seen + width > wanted {
                return range.start + at;
            }
            seen += width;
        }
        range.end
    }

    pub(super) fn position(&self, offset: usize, encoding: Encoding) -> Position {
        let mut offset = offset.min(self.content.len());
        while !self.content.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self
            .lines
            .partition_point(|start| *start <= offset)
            .saturating_sub(1);
        let start = self.lines.get(line).copied().unwrap_or(0);
        Position {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            character: u32::try_from(self.width(start, offset, encoding)).unwrap_or(u32::MAX),
        }
    }

    fn width(&self, start: usize, offset: usize, encoding: Encoding) -> usize {
        let measure = |span: Range<usize>| {
            let text = self.content.get(span).unwrap_or_default();
            encoding.measure(text)
        };
        let near = self
            .last
            .get()
            .filter(|last| last.start == start && last.encoding == encoding);
        let width = match near {
            Some(last) if last.offset <= offset => last.width + measure(last.offset..offset),
            Some(last) if last.offset - offset < offset - start => {
                last.width - measure(offset..last.offset)
            }
            _ => measure(start..offset),
        };
        self.last.set(Some(Measured {
            encoding,
            start,
            offset,
            width,
        }));
        width
    }

    pub(super) fn range(&self, span: &Range<usize>, encoding: Encoding) -> lsp_types::Range {
        lsp_types::Range {
            start: self.position(span.start, encoding),
            end: self.position(span.end, encoding),
        }
    }

    pub(super) fn span(&self, range: lsp_types::Range, encoding: Encoding) -> Range<usize> {
        let start = self.offset(range.start, encoding);
        let end = self.offset(range.end, encoding);
        start.min(end)..end.max(start)
    }

    pub(super) fn whole_lines(&self, first: usize, last: usize, breaks: Breaks) -> String {
        let starts = breaks.starts(&self.content);
        let line = |offset: usize| starts.partition_point(|start| *start <= offset).max(1);
        let (first, last) = (line(first), line(last));
        let start = starts.get(last - 1).copied().unwrap_or_default();
        let next = starts.get(last).copied().unwrap_or(self.content.len());
        let text = self.content.get(start..next).unwrap_or_default();
        let bare = text.trim_start_matches('\u{feff}');
        let end = bare.trim_end_matches(['\r', '\n']).chars().count();
        format!("--range={first}:1-{last}:{}", end + 1)
    }

    pub(super) fn apply(
        &mut self,
        change: TextDocumentContentChangeEvent,
        encoding: Encoding,
    ) -> Option<Fix> {
        let Some(range) = change.range else {
            let fix = difference(&self.content, &change.text);
            *self = Self::new(change.text);
            return Some(fix);
        };
        if self.splits(range.start, encoding) || self.splits(range.end, encoding) {
            return None;
        }
        let span = self.span(range, encoding);
        self.content.replace_range(span.clone(), &change.text);
        self.move_lines(&span, change.text.len());
        self.last.set(None);
        Some(Fix {
            start: span.start,
            end: span.end,
            replacement: change.text,
        })
    }

    fn splits(&self, position: Position, encoding: Encoding) -> bool {
        let at = self.offset(position, encoding);
        let next = self.content.get(at..).and_then(|rest| rest.chars().next());
        let place = self.position(at, encoding);
        place.line == position.line
            && place.character < position.character
            && next.is_some_and(|c| !matches!(c, '\r' | '\n'))
    }

    fn move_lines(&mut self, replaced: &Range<usize>, added: usize) {
        let bytes = self.content.as_bytes();
        let first = self.lines.partition_point(|at| *at < replaced.start);
        let rest = self.lines.partition_point(|at| *at <= replaced.end);
        let inserted: Vec<usize> = (replaced.start..=replaced.start + added)
            .filter(|at| starts_line(bytes, *at))
            .collect();
        let moved = first + inserted.len();
        drop(self.lines.splice(first..rest, inserted));
        for at in self.lines.iter_mut().skip(moved) {
            *at = *at - replaced.len() + added;
        }
    }

    pub(super) fn edit(&self, fix: &Fix, encoding: Encoding) -> TextEdit {
        TextEdit {
            range: self.range(&(fix.start..fix.end), encoding),
            new_text: fix.replacement.clone(),
        }
    }

    pub(super) fn edits_to(&self, updated: &str, encoding: Encoding) -> Vec<TextEdit> {
        let old: Vec<&str> = self.body().split_inclusive('\n').collect();
        let new: Vec<&str> = updated.split_inclusive('\n').collect();
        let offsets = |lines: &[&str], base: usize| -> Vec<usize> {
            std::iter::once(base)
                .chain(lines.iter().scan(base, |at, line| {
                    *at += line.len();
                    Some(*at)
                }))
                .collect()
        };
        let old_at = offsets(&old, self.base());
        let deadline = Instant::now() + LONGEST_DIFF;
        similar::capture_diff_slices_deadline(Algorithm::Myers, &old, &new, Some(deadline))
            .iter()
            .filter(|op| !matches!(op, DiffOp::Equal { .. }))
            .filter_map(|op| {
                let start = *old_at.get(op.old_range().start)?;
                let end = *old_at.get(op.old_range().end)?;
                Some(self.edit(
                    &Fix {
                        start,
                        end,
                        replacement: new.get(op.new_range())?.concat(),
                    },
                    encoding,
                ))
            })
            .collect()
    }
}

fn difference(old: &str, new: &str) -> Fix {
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let old_rest = old.get(start..).unwrap_or_default();
    let new_rest = new.get(start..).unwrap_or_default();
    let same: usize = old_rest
        .chars()
        .rev()
        .zip(new_rest.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    Fix {
        start,
        end: old.len() - same,
        replacement: new_rest
            .get(..new_rest.len() - same)
            .unwrap_or_default()
            .to_owned(),
    }
}

fn starts_line(bytes: &[u8], at: usize) -> bool {
    let before = at.checked_sub(1).and_then(|at| bytes.get(at));
    match before {
        None | Some(b'\n') => true,
        Some(b'\r') => bytes.get(at) != Some(&b'\n'),
        Some(_) => false,
    }
}

pub(super) fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    std::iter::once(0)
        .chain(
            memchr::memchr2_iter(b'\n', b'\r', bytes)
                .filter(|at| bytes.get(*at) == Some(&b'\n') || bytes.get(at + 1) != Some(&b'\n'))
                .map(|at| at + 1),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use lsp_types::{Position, Range, TextDocumentContentChangeEvent};

    use super::{Encoding, Text, line_starts};

    #[test]
    fn lines_are_known_after_every_small_edit() {
        let parts = ["a", "\r", "\n", "\u{1f600}"];
        let texts: Vec<String> = (0..256_usize)
            .map(|seed| (0..4).map(|at| parts[seed >> (2 * at) & 3]).collect())
            .collect();
        for text in &texts {
            let cuts: Vec<usize> = text
                .char_indices()
                .map(|(at, _)| at)
                .chain([text.len()])
                .collect();
            for (at, start) in cuts.iter().enumerate() {
                for end in &cuts[at..] {
                    for added in ["", "\n", "\r", "\r\n", "b\nc\r"] {
                        let mut edited = Text::new(text.clone());
                        edited.content.replace_range(start..end, added);
                        edited.move_lines(&(*start..*end), added.len());
                        assert_eq!(
                            edited.lines,
                            line_starts(&edited.content),
                            "{text:?} {start}..{end} {added:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn many_edits_in_one_message_are_applied_in_order() {
        let mut text = Text::new("one two\n".repeat(1000));
        for line in (0..1000).rev() {
            let place = |character| Position { line, character };
            drop(text.apply(
                TextDocumentContentChangeEvent {
                    range: Some(Range {
                        start: place(4),
                        end: place(7),
                    }),
                    range_length: None,
                    text: "2\n3".to_owned(),
                },
                Encoding::Utf16,
            ));
        }
        assert_eq!(text.body(), "one 2\n3\n".repeat(1000));
        assert_eq!(text.lines, line_starts(&text.content));
    }
}
