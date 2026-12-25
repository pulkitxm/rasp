/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cmp::Ordering;
use std::sync::OnceLock;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

use crate::proto::Span;

const MARK_EVERY: usize = 256;
const TAB: usize = 4;
const JOINER: char = '\u{200d}';
const TEXT_STYLE: char = '\u{fe0e}';
const EMOJI_STYLE: char = '\u{fe0f}';
const FIRST_REGIONAL: char = '\u{1f1e6}';
const LAST_REGIONAL: char = '\u{1f1ff}';
const FIRST_SKIN: char = '\u{1f3fb}';
const LAST_SKIN: char = '\u{1f3ff}';
const FIRST_JAMO: char = '\u{1100}';
const LAST_JAMO: char = '\u{115f}';

#[derive(Debug)]
pub(super) struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    marks: OnceLock<Vec<(usize, usize)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Range {
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl Range {
    pub(super) const FILE: Self = Self {
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 1,
    };

    fn order(&self) -> [usize; 4] {
        let start = [self.start_line, self.start_column];
        let [line, column] = start;
        if self.start_line == self.end_line {
            [line, column, self.end_column, 0]
        } else {
            [line, column, self.end_line, self.end_column]
        }
    }

    pub(super) fn compare(&self, other: &Self) -> Ordering {
        self.order().cmp(&other.order())
    }

    pub(super) fn sorts_before(&self, other: &Self) -> bool {
        self.order() < other.order()
    }
}

fn cluster_width(cluster: &str) -> usize {
    let mut width = 0;
    let mut previous = None;
    let ascii = cluster.starts_with(|c: char| c.is_ascii());
    for c in cluster.chars() {
        match (previous, c) {
            (None, FIRST_REGIONAL..=LAST_REGIONAL) => width = 2,
            (None, c) => width = c.width().unwrap_or(0),
            (Some(_), EMOJI_STYLE) if !ascii => width = 2,
            (Some(_), TEXT_STYLE) if width == 2 && !ascii => width = 1,
            (Some(JOINER | FIRST_REGIONAL..=LAST_REGIONAL | FIRST_JAMO..=LAST_JAMO), _)
            | (Some(_), FIRST_SKIN..=LAST_SKIN) => {}
            (Some(_), c) => width += c.width().unwrap_or(0),
        }
        previous = Some(c);
    }
    width
}

fn width_from(mut column: usize, text: &str) -> usize {
    for (index, part) in text.split('\t').enumerate() {
        if index > 0 {
            column += TAB - column % TAB;
        }
        column += if part.is_ascii() {
            part.bytes().filter(|byte| !byte.is_ascii_control()).count()
        } else {
            part.graphemes(true).map(cluster_width).sum()
        };
    }
    column
}

impl<'a> Lines<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        let breaks = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
        Self {
            text,
            starts: std::iter::once(0)
                .chain(breaks.map(|(at, _)| at + 1))
                .collect(),
            marks: OnceLock::new(),
        }
    }

    fn marks(&self) -> Vec<(usize, usize)> {
        let mut marks = Vec::new();
        let ends = self.starts.iter().skip(1).copied();
        let ends = ends.chain([self.text.len()]);
        for (start, end) in self.starts.iter().copied().zip(ends) {
            if end - start <= 2 * MARK_EVERY {
                continue;
            }
            let bytes = self.text.as_bytes();
            let is_plain = |at: usize| {
                let byte = bytes.get(at).copied().unwrap_or_default();
                (b' '..=b'~').contains(&byte)
            };
            let (mut last, mut column) = (start, 0);
            for at in start + MARK_EVERY..end {
                if at - last >= MARK_EVERY && is_plain(at - 1) && is_plain(at) {
                    let part = self.text.get(last..at).unwrap_or_default();
                    column = width_from(column, part);
                    last = at;
                    marks.push((at, column));
                }
            }
        }
        marks
    }

    fn column(&self, offset: usize) -> (usize, usize) {
        let (line, text) = self.line(offset);
        if text.len() <= 2 * MARK_EVERY {
            return (line, width_from(0, text) + 1);
        }
        let marks = self.marks.get_or_init(|| self.marks());
        let found = marks
            .partition_point(|(at, _)| *at <= offset)
            .checked_sub(1);
        let start = offset - text.len();
        let (at, column) = found
            .and_then(|found| marks.get(found).copied())
            .filter(|(at, _)| *at > start)
            .unwrap_or((start, 0));
        let rest = self.text.get(at..offset).unwrap_or_default();
        (line, width_from(column, rest) + 1)
    }

    fn line(&self, offset: usize) -> (usize, &'a str) {
        let line = self.starts.partition_point(|start| *start <= offset);
        let start = line
            .checked_sub(1)
            .and_then(|line| self.starts.get(line))
            .copied()
            .unwrap_or_default();
        (line, self.text.get(start..offset).unwrap_or_default())
    }

    pub(super) fn range(&self, span: Span) -> Range {
        let (start_line, start_column) = self.column(span.start);
        let (end_line, end_column) = self.column(span.end);
        Range {
            start_line,
            start_column,
            end_line,
            end_column,
        }
    }

    pub(super) fn byte_range(&self, span: Span) -> Range {
        let (start_line, start) = self.line(span.start);
        let (end_line, end) = self.line(span.end);
        Range {
            start_line,
            start_column: start.len() + 1,
            end_line,
            end_column: end.len() + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_measured_like_short_ones() {
        let parts = [
            "ab",
            "\t",
            "é",
            "日",
            "👩\u{200d}👩",
            "e\u{301}",
            "\u{7}",
            "x y",
        ];
        let mut seed = 5_usize;
        let mut line = String::new();
        while line.len() < 5_000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            line.push_str(parts.get((seed >> 8) % parts.len()).unwrap_or(&""));
        }
        let text = format!("first\n{line}\n{line}");
        let lines = Lines::new(&text);
        for (at, _) in text.char_indices() {
            let (line, before) = lines.line(at);
            assert_eq!(lines.column(at), (line, width_from(0, before) + 1));
        }
    }
}
