/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cmp::Ordering;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

use crate::proto::Span;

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

fn text_width(text: &str) -> usize {
    let mut column = 0;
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
        }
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

    fn measured(&self, span: Span, measure: fn(&str) -> usize) -> Range {
        let (start_line, start) = self.line(span.start);
        let (end_line, end) = self.line(span.end);
        Range {
            start_line,
            start_column: measure(start) + 1,
            end_line,
            end_column: measure(end) + 1,
        }
    }

    pub(super) fn range(&self, span: Span) -> Range {
        self.measured(span, text_width)
    }

    pub(super) fn byte_range(&self, span: Span) -> Range {
        self.measured(span, str::len)
    }
}
