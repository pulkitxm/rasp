/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::arena::Arena;
use crate::edit::Replacement;
use crate::input::{Input, Tok, Token};
use crate::layout::{EMPTY_RANGE, TokRange, index_of};
use crate::text::span;
use crate::text::{is_guava_whitespace, lines, newline_len_at};

#[must_use]
pub(crate) const fn is_empty(range: TokRange) -> bool {
    range.0 == range.1
}

#[must_use]
pub(crate) fn union(x: TokRange, y: TokRange) -> TokRange {
    if is_empty(x) {
        y
    } else if is_empty(y) {
        x
    } else {
        (x.0.min(y.0), x.1.max(y.1))
    }
}

#[derive(Debug)]
pub(crate) struct Output<'i> {
    input: &'i Input<'i>,
    blank_lines: Vec<Option<bool>>,
    partial_ranges: &'i [TokRange],
    text: String,
    line_ends: Vec<usize>,
    ranges: Vec<TokRange>,
    input_line: usize,
    last_tok: i32,
    newlines_pending: u32,
    spaces_pending: String,
}

fn is_newline(text: &str) -> bool {
    matches!(text, "\n" | "\r" | "\r\n")
}

const fn position(tok: &Tok) -> usize {
    tok.start as usize
}

impl<'i> Output<'i> {
    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    #[must_use]
    pub(crate) fn new(
        input: &'i Input<'i>,
        blank_lines: Vec<Option<bool>>,
        partial_ranges: &'i [TokRange],
    ) -> Self {
        Self {
            input,
            blank_lines,
            partial_ranges,
            text: String::with_capacity(input.source.len() + input.source.len() / 8),
            line_ends: Vec::with_capacity(input.line_count),
            ranges: Vec::with_capacity(input.line_count),
            input_line: 0,
            last_tok: -1,
            newlines_pending: 0,
            spaces_pending: String::new(),
        }
    }

    fn input_range(&self, line: usize) -> TokRange {
        self.input
            .line_ranges
            .get(line)
            .map_or(EMPTY_RANGE, |&(low, high)| {
                (
                    i32::try_from(low).unwrap_or(i32::MAX),
                    i32::try_from(high).unwrap_or(i32::MAX),
                )
            })
    }

    fn line_start(&self) -> usize {
        self.line_ends.last().copied().unwrap_or(0)
    }

    pub(crate) fn append(&mut self, text: &str, range: TokRange) {
        let has_range = !is_empty(range);
        if has_range {
            self.follow_input(text, range);
        }
        if is_newline(text) {
            self.newlines(1);
        } else {
            let mut range_set = !has_range;
            for line in lines(text) {
                let body = line.trim_end_matches(['\n', '\r']);
                self.append_segment(body, range, &mut range_set);
                if body.len() < line.len() {
                    self.spaces_pending.clear();
                    self.newlines_pending += 1;
                }
            }
        }
        if has_range {
            self.last_tok = range.1;
        }
    }

    fn follow_input(&mut self, text: &str, range: TokRange) {
        let mut saw_newlines = false;
        while self.input_line < self.input.line_count {
            let line = self.input_range(self.input_line);
            if is_empty(line) {
                saw_newlines = true;
            } else if line.1 > range.0 {
                break;
            }
            self.input_line += 1;
        }
        let wanted = usize::try_from(self.last_tok)
            .ok()
            .and_then(|last| self.blank_lines.get(last).copied())
            .unwrap_or(Some(false));
        let comment = text.starts_with("//") || text.starts_with("/*");
        if (saw_newlines && comment) || wanted.unwrap_or(saw_newlines) {
            self.newlines_pending += 1;
        }
    }

    fn append_segment(&mut self, segment: &str, range: TokRange, range_set: &mut bool) {
        let body = segment.trim_end_matches([' ', '\t']);
        if body.is_empty() {
            self.spaces_pending.push_str(segment);
            return;
        }
        if self.newlines_pending > 0 {
            for _ in 0..self.newlines_pending {
                if !self.line_ends.is_empty() || !self.text.is_empty() {
                    self.line_ends.push(self.text.len());
                }
            }
            self.newlines_pending = 0;
            *range_set = is_empty(range);
        }
        self.text.push_str(&self.spaces_pending);
        self.spaces_pending.clear();
        self.text.push_str(body);
        self.spaces_pending
            .push_str(segment.strip_prefix(body).unwrap_or_default());
        if !*range_set {
            let line = self.line_ends.len();
            if self.ranges.len() <= line {
                self.ranges.resize(line + 1, EMPTY_RANGE);
            }
            if let Some(slot) = self.ranges.get_mut(line) {
                *slot = union(*slot, range);
            }
            *range_set = true;
        }
    }

    pub(crate) fn newlines(&mut self, count: u32) {
        if count == 1 {
            self.newlines_pending = self.newlines_pending.max(1);
        } else {
            self.newlines_pending += count;
        }
        self.spaces_pending.clear();
    }

    pub(crate) fn indent(&mut self, spaces: i32) {
        for _ in 0..spaces {
            self.spaces_pending.push(' ');
        }
    }

    pub(crate) fn flush(&mut self) {
        let start = self.line_start();
        let line = span(&self.text, start, self.text.len());
        if line.chars().all(is_guava_whitespace) {
            self.text.truncate(start);
        } else {
            self.line_ends.push(self.text.len());
        }
        self.ranges
            .resize(self.line_ends.len().max(self.ranges.len()), EMPTY_RANGE);
        let last = self.last_index();
        self.ranges.push((last, last + 1));
    }

    fn last_index(&self) -> i32 {
        i32::try_from(self.input.last_index).unwrap_or(i32::MAX)
    }

    fn line(&self, index: usize) -> &str {
        let previous = index.checked_sub(1).and_then(|i| self.line_ends.get(i));
        let end = self.line_ends.get(index).copied();
        span(
            &self.text,
            previous.copied().unwrap_or(0),
            end.unwrap_or(self.text.len()),
        )
    }

    const fn line_count(&self) -> usize {
        self.line_ends.len()
    }

    fn lines_by_tok(&self) -> Arena<(usize, usize)> {
        let mut map = vec![(0, 0); self.input.last_index as usize + 1];
        for line in 0..=self.line_count() {
            let range = self.ranges.get(line).copied().unwrap_or(EMPTY_RANGE);
            for tok in range.0.max(0)..range.1 {
                if let Some(entry) = usize::try_from(tok).ok().and_then(|tok| map.get_mut(tok)) {
                    if entry.1 == 0 {
                        entry.0 = line;
                    }
                    entry.1 = line + 1;
                }
            }
        }
        map.into()
    }

    fn token(&self, tok: i32) -> &Token {
        let next = self
            .input
            .tokens
            .partition_point(|token| index_of(&self.input.first_numbered(token)) <= tok);
        &self.input.tokens[next.saturating_sub(1)]
    }

    fn partial_range(&self, tok: i32) -> Option<TokRange> {
        let next = self.partial_ranges.partition_point(|range| range.0 <= tok);
        let range = *self.partial_ranges.get(next.checked_sub(1)?)?;
        (tok <= range.1).then_some(range)
    }

    #[must_use]
    pub(crate) fn replacements(&self, wanted: &[TokRange], separator: &str) -> Vec<Replacement> {
        let by_tok = self.lines_by_tok();
        let mut breakable: Vec<TokRange> = wanted
            .iter()
            .filter(|range| !is_empty(**range))
            .filter_map(|range| {
                let low = self.partial_range(range.0.max(0))?;
                let high = self.partial_range((range.1 - 1).min(self.last_index()))?;
                Some((low.0, high.1 + 1))
            })
            .collect();
        breakable.sort_unstable();
        let mut merged: Vec<TokRange> = Vec::new();
        for range in breakable {
            match merged.last_mut() {
                Some(last) if range.0 <= last.1 => last.1 = last.1.max(range.1),
                _ => merged.push(range),
            }
        }
        merged
            .iter()
            .map(|range| self.replacement(*range, &by_tok, separator))
            .collect()
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn replacement(
        &self,
        range: TokRange,
        by_tok: &Arena<(usize, usize)>,
        separator: &str,
    ) -> Replacement {
        let source = self.input.source;
        let first = self.input.first_numbered(self.token(range.0));
        let last = self.input.last_numbered(self.token(range.1 - 1));
        let from = span(source, 0, position(&first))
            .trim_end_matches(is_guava_whitespace)
            .len();
        let mut line = by_tok[first.index.unwrap_or(0) as usize].0;
        while line > 0 && self.line(line - 1).is_empty() {
            line -= 1;
        }
        let end = by_tok[last.index.unwrap_or(0) as usize].1;
        let mut text = String::new();
        while line < end {
            if line < self.line_count() {
                if line > 0 {
                    text.push_str(separator);
                }
                text.push_str(self.line(line));
            }
            line += 1;
        }
        let mut to = last.end as usize;
        if index_of(&last) == self.last_index() - 1 {
            to = source.len();
        }
        let mut newline = None;
        while let Some(next) = span(source, to, source.len())
            .chars()
            .next()
            .filter(|c| is_guava_whitespace(*c))
        {
            let newline_len = newline_len_at(source, to);
            if newline_len > 0 {
                newline = Some(to);
                to += newline_len;
            } else {
                to += next.len_utf8();
            }
        }
        if let Some(newline) = newline {
            to = newline;
        } else {
            text.push_str(separator);
        }
        while line < self.line_count() {
            let after = self.line(line);
            if let Some(indent) = after.find(|c| !is_guava_whitespace(c)) {
                if newline.is_none() {
                    text.push_str(span(after, 0, indent));
                }
                break;
            }
            text.push_str(separator);
            line += 1;
        }
        Replacement {
            range: from..to,
            text,
        }
    }
}
