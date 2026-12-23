/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use super::super::text::{find_byte, is_space_or_tab, run_end};
use super::FencedCode;
use super::entities::unescape;
use super::html::{self, Closer};
use super::link::DefinitionScanner;
use crate::arena::Arena;
use crate::text::span;
use std::borrow::Cow;
use std::ops::Range;

const CODE_INDENT: usize = 4;
const MAX_OPEN_BLOCKS: usize = 8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockKind {
    Document,
    BlockQuote,
    List {
        marker: u8,
    },
    ListItem {
        marker_indent: usize,
        content_indent: usize,
    },
    Paragraph,
    Heading,
    FencedCode {
        index: usize,
        indent: usize,
    },
    Html {
        closer: Closer,
        finished: bool,
    },
    Table {
        lazy: bool,
    },
    Unsupported,
}

impl BlockKind {
    const fn is_container(self) -> bool {
        matches!(
            self,
            Self::Document | Self::BlockQuote | Self::List { .. } | Self::ListItem { .. }
        )
    }

    const fn can_contain(self, child: Self) -> bool {
        match self {
            Self::List { .. } => matches!(child, Self::ListItem { .. }),
            _ => self.is_container(),
        }
    }

    const fn accepts_lazy_lines(self) -> bool {
        matches!(self, Self::Paragraph | Self::Table { lazy: true })
    }
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone, Copy)]
pub(super) struct Line {
    pub start: usize,
    pub end: usize,
    span_start: usize,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(super) struct Node {
    pub kind: BlockKind,
    pub parent: usize,
    pub start: Option<usize>,
    pub end: usize,
    pub lines: Range<usize>,
    pub removed: bool,
    has_child: bool,
    source_index: usize,
}

pub(super) struct Fence {
    character: u8,
    opening: usize,
    closing: usize,
    info: Range<usize>,
    lines: Vec<Range<usize>>,
}

impl Fence {
    pub(super) fn finish(self, input: &str) -> FencedCode<'_> {
        let visible = |range: Range<usize>| -> Cow<'_, str> {
            let text = span(input, range.start, range.end);
            if text.contains('\0') {
                text.replace('\0', "\u{FFFD}").into()
            } else {
                text.into()
            }
        };
        let ticks = |count: usize| char::from(self.character).to_string().repeat(count);
        let info = visible(self.info);
        FencedCode {
            start: ticks(self.opening) + &unescape(info.trim_matches(|ch| ch <= ' ')),
            end: ticks(self.closing),
            lines: self.lines.into_iter().map(visible).collect(),
        }
    }
}

enum Continue {
    No,
    Finished,
    AtIndex(usize),
    AtColumn(usize),
}

enum Start {
    Quote { column: usize },
    Heading { content: Range<usize> },
    Fence(Fence),
    Html(Closer),
    List(ListStart),
    Table,
    Unsupported,
}

struct ListStart {
    marker: u8,
    marker_indent: usize,
    content_column: usize,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(super) struct BlockParser<'a> {
    input: &'a str,
    pub nodes: Arena<Node>,
    pub lines: Arena<Line>,
    pub fences: Arena<Fence>,
    open: Arena<usize>,
    definition: DefinitionScanner,
    line: &'a str,
    line_start: usize,
    index: usize,
    column: usize,
    next_index: usize,
    next_column: usize,
    unsupported: bool,
    pub too_deep: bool,
}

impl<'a> BlockParser<'a> {
    pub(super) fn parse(input: &'a str) -> Self {
        let mut parser = Self {
            input,
            nodes: vec![Node::new(BlockKind::Document, 0, 0)].into(),
            lines: Arena::default(),
            fences: Arena::default(),
            open: vec![0].into(),
            definition: DefinitionScanner::default(),
            line: "",
            line_start: 0,
            index: 0,
            column: 0,
            next_index: 0,
            next_column: 0,
            unsupported: false,
            too_deep: false,
        };
        let mut start = 0;
        while start < input.len() && !parser.unsupported && !parser.too_deep {
            let end = find_byte(input.as_bytes(), start, b'\n').unwrap_or(input.len());
            parser.line = span(input, start, end);
            parser.line_start = start;
            parser.index = 0;
            parser.column = 0;
            parser.parse_line();
            start = end + 1;
        }
        parser
    }

    fn byte(&self, index: usize) -> Option<u8> {
        self.line.as_bytes().get(index).copied()
    }

    const fn indent(&self) -> usize {
        self.next_column - self.column
    }

    const fn is_blank(&self) -> bool {
        self.next_index == self.line.len()
    }

    fn active(&self) -> usize {
        self.open.last().copied().unwrap_or(0)
    }

    fn kind(&self, node: usize) -> BlockKind {
        self.nodes[node].kind
    }

    fn parse_line(&mut self) {
        let mut matches = 1;
        while matches < self.open.len() {
            let node = self.open[matches];
            self.find_next_non_space();
            let index = self.index;
            match self.try_continue(node) {
                Continue::No => break,
                Continue::Finished => {
                    self.nodes[node].source_index = index;
                    self.add_source_spans();
                    self.open.truncate(matches);
                    return;
                }
                Continue::AtIndex(new_index) => self.set_index(new_index),
                Continue::AtColumn(new_column) => self.set_column(new_column),
            }
            self.nodes[node].source_index = index;
            matches += 1;
        }
        let mut block = self.open[matches - 1];
        let mut last_index = self.index;
        let mut started = false;
        let mut try_starts =
            self.kind(block) == BlockKind::Paragraph || self.kind(block).is_container();
        while try_starts {
            last_index = self.index;
            self.find_next_non_space();
            let Some(start) = self.find_block_start(block) else {
                self.set_index(self.next_index);
                break;
            };
            started = true;
            self.open.truncate(matches);
            block = self.start_block(start);
            matches = self.open.len();
            self.too_deep = matches > MAX_OPEN_BLOCKS;
            try_starts = self.kind(block).is_container() && !self.too_deep;
        }
        if self.unsupported {
            self.index = self.line.len();
            self.add_source_spans();
            return;
        }
        let blank = self.is_blank();
        if !started && !blank && self.kind(self.active()).accepts_lazy_lines() {
            let active = self.active();
            self.nodes[active].source_index = last_index;
            self.add_line();
            return;
        }
        self.open.truncate(matches);
        if !self.kind(block).is_container() {
            self.add_line();
        } else if blank {
            self.add_source_spans();
        } else {
            self.start_paragraph(last_index);
            self.add_line();
        }
    }

    fn start_paragraph(&mut self, source_index: usize) {
        let paragraph = self.add_child(BlockKind::Paragraph, source_index);
        self.nodes[paragraph].lines = self.lines.len()..self.lines.len();
        self.definition = DefinitionScanner::default();
    }

    fn find_next_non_space(&mut self) {
        let mut index = self.index;
        let mut column = self.column;
        while let Some(byte) = self.byte(index) {
            column += match byte {
                b' ' => 1,
                b'\t' => columns_to_tab_stop(column),
                _ => break,
            };
            index += 1;
        }
        self.next_index = index;
        self.next_column = column;
    }

    fn set_index(&mut self, new_index: usize) {
        if new_index >= self.next_index {
            self.index = self.next_index;
            self.column = self.next_column;
        }
        while self.index < new_index && self.index < self.line.len() {
            self.advance();
        }
    }

    fn set_column(&mut self, new_column: usize) {
        if new_column >= self.next_column {
            self.index = self.next_index;
            self.column = self.next_column;
        }
        while self.column < new_column && self.index < self.line.len() {
            self.advance();
        }
        if self.column > new_column {
            self.index -= 1;
            self.column = new_column;
        }
    }

    fn advance(&mut self) {
        let tab = self.byte(self.index) == Some(b'\t');
        self.index += 1;
        self.column += if tab {
            columns_to_tab_stop(self.column)
        } else {
            1
        };
    }

    fn quote_column(&self) -> Option<usize> {
        if self.indent() >= CODE_INDENT || self.byte(self.next_index) != Some(b'>') {
            return None;
        }
        let space = self.byte(self.next_index + 1).is_some_and(is_space_or_tab);
        Some(self.next_column + 1 + usize::from(space))
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn try_continue(&mut self, node: usize) -> Continue {
        let here = Continue::AtIndex(self.index);
        match self.kind(node) {
            BlockKind::Document | BlockKind::List { .. } => here,
            BlockKind::BlockQuote => self.quote_column().map_or(Continue::No, Continue::AtColumn),
            BlockKind::ListItem { content_indent, .. } => {
                if self.is_blank() {
                    if self.nodes[node].has_child {
                        Continue::AtIndex(self.next_index)
                    } else {
                        Continue::No
                    }
                } else if self.indent() >= content_indent {
                    Continue::AtColumn(self.column + content_indent)
                } else {
                    Continue::No
                }
            }
            BlockKind::Paragraph if self.is_blank() => Continue::No,
            BlockKind::Paragraph => here,
            BlockKind::Html { finished: true, .. } => Continue::No,
            BlockKind::Html {
                closer: Closer::BlankLine,
                ..
            } if self.is_blank() => Continue::No,
            BlockKind::Html { .. } => here,
            BlockKind::FencedCode { index, indent } => self.continue_fence(index, indent),
            BlockKind::Table { .. } => self.continue_table(node),
            BlockKind::Heading | BlockKind::Unsupported => Continue::No,
        }
    }

    fn continue_fence(&mut self, fence: usize, indent: usize) -> Continue {
        let bytes = self.line.as_bytes();
        let Fence {
            character, opening, ..
        } = self.fences[fence];
        if self.indent() < CODE_INDENT && !self.is_blank() {
            let end = run_end(bytes, self.next_index, |byte| byte == character);
            let count = end - self.next_index;
            if count >= opening && run_end(bytes, end, is_space_or_tab) == bytes.len() {
                self.fences[fence].closing = count;
                return Continue::Finished;
            }
        }
        let spaces = bytes
            .iter()
            .skip(self.index)
            .take(indent)
            .take_while(|&&byte| byte == b' ');
        Continue::AtIndex(self.index + spaces.count())
    }

    fn continue_table(&mut self, node: usize) -> Continue {
        let bytes = self.line.as_bytes();
        let Some(pipe) = find_byte(bytes, self.next_index, b'|') else {
            return Continue::No;
        };
        if pipe == self.next_index && run_end(bytes, pipe + 1, is_space_or_tab) == bytes.len() {
            self.nodes[node].kind = BlockKind::Table { lazy: false };
            return Continue::No;
        }
        Continue::AtIndex(self.index)
    }

    fn find_block_start(&self, block: usize) -> Option<Start> {
        let byte = self.byte(self.next_index)?;
        let paragraph = self.kind(block) == BlockKind::Paragraph;
        if byte.is_ascii_alphabetic() && self.indent() < CODE_INDENT {
            return None;
        }
        if paragraph && self.starts_table(block) {
            return Some(Start::Table);
        }
        if self.indent() >= CODE_INDENT {
            let in_paragraph = self.kind(self.active()) == BlockKind::Paragraph;
            return (!in_paragraph).then_some(Start::Unsupported);
        }
        match byte {
            b'>' => return self.quote_column().map(|column| Start::Quote { column }),
            b'#' => return self.heading_start(),
            b'=' if paragraph && self.is_run_of(b'=') => return Some(Start::Unsupported),
            b'-' if paragraph && self.is_run_of(b'-') => return Some(Start::Unsupported),
            b'`' | b'~' => return self.fence_start(byte),
            b'<' => {
                let lazy = self.kind(self.active()).accepts_lazy_lines();
                return html::block_start(
                    span(self.line, self.next_index, self.line.len()),
                    !paragraph && !lazy,
                )
                .map(Start::Html);
            }
            _ => {}
        }
        if self.is_thematic_break(byte) {
            return Some(Start::Unsupported);
        }
        self.list_start(paragraph).map(Start::List)
    }

    fn is_run_of(&self, marker: u8) -> bool {
        let bytes = self.line.as_bytes();
        let end = run_end(bytes, self.next_index, |byte| byte == marker);
        run_end(bytes, end, is_space_or_tab) == bytes.len()
    }

    fn is_thematic_break(&self, marker: u8) -> bool {
        let rest = self
            .line
            .as_bytes()
            .get(self.next_index..)
            .unwrap_or_default();
        matches!(marker, b'-' | b'_' | b'*')
            && rest
                .iter()
                .all(|&byte| byte == marker || is_space_or_tab(byte))
            && rest.iter().filter(|&&byte| byte == marker).nth(2).is_some()
    }

    fn heading_start(&self) -> Option<Start> {
        let bytes = self.line.as_bytes();
        let marker_end = run_end(bytes, self.next_index, |byte| byte == b'#');
        if marker_end - self.next_index > 6
            || self
                .byte(marker_end)
                .is_some_and(|byte| !is_space_or_tab(byte))
        {
            return None;
        }
        let is_space = super::super::text::is_space;
        let start = run_end(bytes, marker_end, is_space);
        let mut end = start;
        let mut at = start;
        let mut hash_can_end = true;
        while let Some(byte) = self.byte(at) {
            match byte {
                b'#' if hash_can_end => {
                    let hashes_end = run_end(bytes, at, |byte| byte == b'#');
                    at = run_end(bytes, hashes_end, is_space);
                    hash_can_end = at > hashes_end;
                    if at < bytes.len() {
                        end = at;
                    }
                }
                b' ' | b'\t' => {
                    hash_can_end = true;
                    at += 1;
                }
                _ => {
                    hash_can_end &= byte == b'#';
                    at += 1;
                    end = at;
                }
            }
        }
        Some(Start::Heading {
            content: start..end,
        })
    }

    fn fence_start(&self, character: u8) -> Option<Start> {
        let bytes = self.line.as_bytes();
        let info = run_end(bytes, self.next_index, |byte| byte == character);
        let opening = info - self.next_index;
        let mixed = matches!(self.byte(info), Some(b'`' | b'~'));
        let ticks_in_info = character == b'`' && bytes.iter().skip(info).any(|&byte| byte == b'`');
        if opening < 3 || mixed || ticks_in_info {
            return None;
        }
        let info = self.line_start + info..self.line_start + bytes.len();
        Some(Start::Fence(Fence {
            character,
            opening,
            closing: opening,
            info,
            lines: Vec::new(),
        }))
    }

    fn list_start(&self, in_paragraph: bool) -> Option<ListStart> {
        const MAX_DIGITS: usize = 9;
        let bytes = self.line.as_bytes();
        let marker_start = self.next_index;
        let marker_index = match bytes.get(marker_start)? {
            b'-' | b'+' | b'*' => marker_start,
            b'0'..=b'9' => {
                let end = run_end(bytes, marker_start, |byte| byte.is_ascii_digit());
                let number = bytes.get(marker_start..end)?;
                let is_one = number
                    .strip_suffix(b"1")
                    .is_some_and(|zeros| zeros.iter().all(|&byte| byte == b'0'));
                if number.len() > MAX_DIGITS || (in_paragraph && !is_one) {
                    return None;
                }
                end
            }
            _ => return None,
        };
        let marker = self.byte(marker_index)?;
        let ordered = marker_index > marker_start;
        if ordered && !matches!(marker, b'.' | b')') {
            return None;
        }
        let after = marker_index + 1;
        if self.byte(after).is_some_and(|byte| !is_space_or_tab(byte)) {
            return None;
        }
        let column_after = self.next_column + after - marker_start;
        let mut content_column = column_after;
        let mut has_content = false;
        for &byte in bytes.iter().skip(after) {
            content_column += match byte {
                b'\t' => columns_to_tab_stop(content_column),
                b' ' => 1,
                _ => {
                    has_content = true;
                    break;
                }
            };
        }
        if in_paragraph && !has_content {
            return None;
        }
        if !has_content || content_column - column_after > CODE_INDENT {
            content_column = column_after + 1;
        }
        Some(ListStart {
            marker,
            marker_indent: self.indent(),
            content_column,
        })
    }

    fn starts_table(&self, paragraph: usize) -> bool {
        let Some(header) = self.lines.part(self.nodes[paragraph].lines.clone()).last() else {
            return false;
        };
        let header = span(self.input, header.start, header.end).as_bytes();
        let line = self.line.as_bytes().get(self.index..).unwrap_or_default();
        separator_columns(line).is_some_and(|columns| {
            columns > 0 && header.contains(&b'|') && columns >= count_cells(header)
        })
    }

    fn start_block(&mut self, start: Start) -> usize {
        let source_index = self.index;
        let end = self.line.len();
        match start {
            Start::Quote { column } => {
                self.set_column(column);
                self.add_child(BlockKind::BlockQuote, source_index)
            }
            Start::Heading { content } => {
                self.set_index(end);
                let heading = self.add_child(BlockKind::Heading, source_index);
                self.push_line(heading, content);
                heading
            }
            Start::Fence(fence) => {
                let index = self.fences.len();
                let kind = BlockKind::FencedCode {
                    index,
                    indent: self.indent(),
                };
                self.set_index(self.next_index + fence.opening);
                self.fences.push(fence);
                self.add_child(kind, source_index)
            }
            Start::Html(closer) => {
                self.set_index(source_index);
                self.add_child(
                    BlockKind::Html {
                        closer,
                        finished: false,
                    },
                    source_index,
                )
            }
            Start::List(list) => self.start_list(&list, source_index),
            Start::Table => {
                self.set_index(source_index);
                self.start_table(source_index)
            }
            Start::Unsupported => {
                self.unsupported = true;
                self.add_child(BlockKind::Unsupported, source_index)
            }
        }
    }

    fn start_list(&mut self, start: &ListStart, source_index: usize) -> usize {
        let item = BlockKind::ListItem {
            marker_indent: start.marker_indent,
            content_indent: start.content_column - self.column,
        };
        self.set_column(start.content_column);
        let list = BlockKind::List {
            marker: start.marker,
        };
        if self.kind(self.active()) != list {
            _ = self.add_child(list, source_index);
        }
        self.add_child(item, source_index)
    }

    fn start_table(&mut self, source_index: usize) -> usize {
        let paragraph = self.active();
        _ = self.open.pop();
        let header = self.lines.pop();
        let node = &mut self.nodes[paragraph];
        node.lines.end -= 1;
        if node.lines.is_empty() {
            node.removed = true;
        } else {
            node.end = self.lines[node.lines.end - 1].end;
        }
        let table = self.add_child(BlockKind::Table { lazy: true }, source_index);
        self.nodes[table].start = header.map(|line| line.span_start);
        table
    }

    fn add_child(&mut self, kind: BlockKind, source_index: usize) -> usize {
        while !self.kind(self.active()).can_contain(kind) {
            _ = self.open.pop();
        }
        let parent = self.active();
        self.nodes[parent].has_child = true;
        let node = self.nodes.len();
        self.nodes.push(Node::new(kind, parent, source_index));
        self.open.push(node);
        node
    }

    fn push_line(&mut self, node: usize, content: Range<usize>) {
        let base = self.line_start;
        self.lines.push(Line {
            start: base + content.start,
            end: base + content.end,
            span_start: base + self.nodes[node].source_index.min(self.index),
        });
        self.nodes[node].lines = match self.nodes[node].lines.clone() {
            lines if lines.is_empty() => self.lines.len() - 1..self.lines.len(),
            lines => lines.start..self.lines.len(),
        };
    }

    fn add_line(&mut self) {
        let active = self.active();
        let content = span(self.line, self.index, self.line.len());
        match self.kind(active) {
            BlockKind::Paragraph => {
                if self.definition.finds_definition(content) {
                    self.unsupported = true;
                    self.nodes[active].kind = BlockKind::Unsupported;
                }
                self.push_line(active, self.index..self.line.len());
            }
            BlockKind::FencedCode { index, .. } if self.nodes[active].start.is_some() => {
                let base = self.line_start;
                self.fences[index]
                    .lines
                    .push(base + self.index..base + self.line.len());
            }
            BlockKind::Html {
                closer,
                finished: false,
            } if closer.closes(content) => {
                self.nodes[active].kind = BlockKind::Html {
                    closer,
                    finished: true,
                };
            }
            _ => {}
        }
        self.add_source_spans();
    }

    fn add_source_spans(&mut self) {
        for &node in self.open.iter().skip(1) {
            let node = &mut self.nodes[node];
            let start = node.source_index.min(self.index);
            if start < self.line.len() {
                _ = node.start.get_or_insert(self.line_start + start);
                node.end = self.line_start + self.line.len();
            }
        }
    }
}

impl Node {
    const fn new(kind: BlockKind, parent: usize, source_index: usize) -> Self {
        Self {
            kind,
            parent,
            start: None,
            end: 0,
            lines: 0..0,
            removed: false,
            has_child: false,
            source_index,
        }
    }
}

const fn columns_to_tab_stop(column: usize) -> usize {
    CODE_INDENT - column % CODE_INDENT
}

fn separator_columns(text: &[u8]) -> Option<usize> {
    let mut columns = 0;
    let mut pipes = 0;
    let mut has_pipe = false;
    let mut at = 0;
    while let Some(&byte) = text.get(at) {
        match byte {
            b'|' => {
                pipes += 1;
                if pipes > 1 {
                    return None;
                }
                has_pipe = true;
                at += 1;
            }
            b'-' | b':' => {
                if pipes == 0 && columns > 0 {
                    return None;
                }
                let dashes = at + usize::from(byte == b':');
                let end = run_end(text, dashes, |byte| byte == b'-');
                if end == dashes {
                    return None;
                }
                at = end + usize::from(text.get(end) == Some(&b':'));
                columns += 1;
                pipes = 0;
            }
            b' ' | b'\t' => at += 1,
            _ => return None,
        }
    }
    has_pipe.then_some(columns)
}

fn count_cells(row: &[u8]) -> usize {
    let start = run_end(row, 0, is_space_or_tab);
    let (start, end) = if row.get(start) == Some(&b'|') {
        let trailing = row
            .iter()
            .skip(start + 1)
            .rev()
            .take_while(|&&byte| is_space_or_tab(byte));
        (start + 1, row.len() - trailing.count())
    } else {
        (start, row.len())
    };
    let mut cells = 0;
    let mut has_content = false;
    let mut at = start;
    while at < end
        && let Some(&byte) = row.get(at)
    {
        match byte {
            b'|' => {
                cells += 1;
                has_content = false;
            }
            byte => {
                has_content = true;
                at += usize::from(byte == b'\\' && at + 1 < end && row.get(at + 1) == Some(&b'|'));
            }
        }
        at += 1;
    }
    cells + usize::from(has_content)
}
