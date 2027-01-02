/*! Tokens that can be broken or reflowed, ported from `clang/lib/Format/BreakableToken.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::budget::push_repeated;
use crate::encoding::{
    code_point_num_bytes, column_width, column_width_with_tabs, escape_sequence_length,
};
use crate::kinds::TT;
use crate::numbers::saturate;
use crate::posix_regex::PosixRegex;
use crate::state::LineState;
use crate::style::{FormatStyle, ReflowCommentsStyle};
use crate::token::{FormatToken, Tok};
use crate::whitespace::WhitespaceManager;

const REFLOW_PREFIX: &str = " ";
const DECORATION: &str = "* ";

const C_STYLE_PREFIXES: [&str; 6] = ["///<", "//!<", "///", "//!", "//:", "//"];
const TEXT_PROTO_PREFIXES: [&str; 5] = ["####", "###", "##", "//", "#"];

const SPECIAL_PREFIXES: [&str; 9] = ["@", "\\", "TODO", "FIXME", "XXX", "-# ", "- ", "+ ", "* "];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub offset: u32,
    pub length: u32,
}

impl Split {
    pub const fn new(offset: u32, length: u32) -> Self {
        Self { offset, length }
    }

    pub const fn end(self) -> u32 {
        self.offset.wrapping_add(self.length)
    }

    pub const fn length_after_compression(self, remaining_token_columns: u32) -> u32 {
        remaining_token_columns
            .wrapping_add(1)
            .wrapping_sub(self.length)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    const fn len(self) -> usize {
        self.end - self.start
    }

    const fn is_empty(self) -> bool {
        self.start == self.end
    }

    fn of(self, text: &str) -> &str {
        text.get(self.start..self.end).unwrap_or("")
    }

    fn skip(self, count: usize) -> Self {
        Self::new((self.start + count).min(self.end), self.end)
    }

    fn trim_start(self, text: &str) -> Self {
        let bytes = self.of(text).bytes();
        self.skip(bytes.take_while(|byte| is_blank(*byte)).count())
    }

    fn trim_end(self, text: &str) -> Self {
        let bytes = self.of(text).bytes().rev();
        Self::new(
            self.start,
            self.end - bytes.take_while(|byte| is_blank(*byte)).count(),
        )
    }
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\x0b' | b'\x0c' | b'\r')
}

const fn is_horizontal_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\x0b' | b'\x0c')
}

fn trim_blanks(text: &str) -> &str {
    Span::new(0, text.len())
        .trim_start(text)
        .trim_end(text)
        .of(text)
}

fn trim_start(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
}

fn tail(text: &str, offset: usize) -> &str {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset += 1;
    }
    text.get(offset..).unwrap_or("")
}

fn range(text: &str, offset: u32, length: u32) -> &str {
    let text = tail(text, offset as usize);
    let mut end = (length as usize).min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    text.get(..end).unwrap_or("")
}

fn up_to(bytes: &[u8], end: usize) -> &[u8] {
    bytes.get(..end).unwrap_or(bytes)
}

fn last_blank_before(bytes: &[u8], end: usize) -> Option<usize> {
    up_to(bytes, end).iter().rposition(|byte| is_blank(*byte))
}

fn last_non_blank_before(bytes: &[u8], end: usize) -> Option<usize> {
    up_to(bytes, end).iter().rposition(|byte| !is_blank(*byte))
}

fn first_blank_from(bytes: &[u8], start: usize) -> Option<usize> {
    bytes
        .get(start..)?
        .iter()
        .position(|byte| is_blank(*byte))
        .map(|position| start + position)
}

fn first_non_blank(bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|byte| !is_blank(*byte))
}

fn numbered_list_item(bytes: &[u8]) -> Option<&[u8]> {
    let (first, rest) = bytes.split_first()?;
    if !matches!(first, b'1'..=b'9') {
        return None;
    }
    match rest {
        [b'0'..=b'9', b'.', rest @ ..] | [b'.', rest @ ..] => Some(rest),
        _ => None,
    }
}

fn byte_range_width(
    text: &str,
    start: usize,
    end: usize,
    start_column: u32,
    tab_width: u32,
) -> u32 {
    let end = end.min(text.len());
    let bytes = text.as_bytes().get(start..end).unwrap_or_default();
    if let [byte] = bytes
        && byte.is_ascii()
        && *byte != b'\t'
    {
        return 1;
    }
    if let Some(slice) = text.get(start..end) {
        return column_width_with_tabs(slice, start_column, tab_width);
    }
    let mut total = 0_u32;
    let mut segment_start = start;
    for (index, segment) in bytes.split(|byte| *byte == b'\t').enumerate() {
        if index != 0 && tab_width != 0 {
            total = total.wrapping_add(tab_width - total.wrapping_add(start_column) % tab_width);
        }
        let segment_end = segment_start + segment.len();
        total = total.wrapping_add(
            text.get(segment_start..segment_end)
                .map_or_else(|| saturate(segment.len()), column_width),
        );
        segment_start = segment_end + 1;
    }
    total
}

fn line_comment_known_prefix(comment: &str, style: &FormatStyle) -> &'static str {
    let known: &[&'static str] = if style.is_text_proto() {
        &TEXT_PROTO_PREFIXES
    } else {
        &C_STYLE_PREFIXES
    };
    known
        .iter()
        .find(|prefix| comment.starts_with(**prefix))
        .copied()
        .unwrap_or("")
}

fn changes_a_prefix(prefix: &str, content: &[u8]) -> bool {
    match content.first() {
        Some(b'!' | b'/' | b':') => true,
        Some(b'<') => matches!(prefix, "///" | "//!"),
        _ => false,
    }
}

fn comment_split(
    text: &str,
    content_start_column: u32,
    column_limit: u32,
    style: &FormatStyle,
    decoration_ends_with_star: bool,
    joined_prefix: Option<&str>,
) -> Option<Split> {
    if column_limit <= content_start_column.wrapping_add(1) {
        return None;
    }
    let bytes = text.as_bytes();
    let max_split = column_limit
        .wrapping_sub(content_start_column)
        .wrapping_add(1);
    let mut max_split_bytes = 0;
    let mut num_chars = 0_u32;
    while num_chars < max_split
        && let Some(first) = bytes.get(max_split_bytes)
    {
        let bytes_in_char = code_point_num_bytes(*first) as usize;
        num_chars = num_chars.wrapping_add(byte_range_width(
            text,
            max_split_bytes,
            max_split_bytes + bytes_in_char,
            content_start_column.wrapping_add(num_chars),
            style.tab_width,
        ));
        max_split_bytes += bytes_in_char;
    }

    let would_mark = |offset: usize| {
        let rest = bytes.get(offset..).unwrap_or_default();
        let word = first_non_blank(rest).and_then(|start| rest.get(start..));
        joined_prefix
            .zip(word)
            .is_some_and(|(prefix, word)| changes_a_prefix(prefix, word))
    };
    let mut space_offset = last_blank_before(bytes, max_split_bytes);
    while let Some(offset) = space_offset {
        if style.is_cpp()
            && let Some(last_non_blank) = last_non_blank_before(bytes, offset)
            && bytes.get(last_non_blank) == Some(&b'\\')
        {
            space_offset = last_blank_before(bytes, last_non_blank);
            continue;
        }
        let rest = bytes.get(offset..).unwrap_or_default();
        let word = first_non_blank(rest).and_then(|start| rest.get(start..));
        if would_mark(offset) || word.and_then(numbered_list_item).is_some() {
            space_offset = last_blank_before(bytes, offset);
            continue;
        }
        break;
    }

    if space_offset.is_none_or(|offset| last_non_blank_before(bytes, offset).is_none()) {
        let first_non_whitespace = first_non_blank(bytes)?;
        space_offset = first_blank_from(bytes, max_split_bytes.max(first_non_whitespace));
        let width = byte_range_width(text, 0, bytes.len(), content_start_column, style.tab_width);
        while let Some(offset) = space_offset
            && let Some(last_non_blank) = last_non_blank_before(bytes, offset)
        {
            if would_mark(offset) {
                return None;
            }
            if bytes.get(last_non_blank) != Some(&b'\\') {
                break;
            }
            let next = bytes.get(offset..).and_then(first_non_blank)?;
            let blanks = saturate(offset + next - last_non_blank - 1);
            let fits_with_one_blank =
                content_start_column.saturating_add(width) < column_limit.saturating_add(blanks);
            if fits_with_one_blank {
                break;
            }
            space_offset = first_blank_from(bytes, offset + next);
        }
    }
    let offset = space_offset.filter(|offset| *offset != 0)?;
    if offset == 1 && bytes.first() == Some(&b'*') {
        return None;
    }
    let before_cut = last_non_blank_before(bytes, offset).map_or(0, |last| last + 1);
    let after_cut = if decoration_ends_with_star {
        offset
    } else {
        bytes
            .get(offset..)
            .and_then(first_non_blank)
            .map_or(bytes.len(), |position| offset + position)
    };
    Some(Split::new(
        saturate(before_cut),
        saturate(after_cut.saturating_sub(before_cut)),
    ))
}

fn escape_length(text: &str) -> usize {
    let is_delimited = ["\\x{", "\\o{", "\\u{", "\\N{"]
        .iter()
        .any(|start| text.starts_with(start));
    is_delimited
        .then(|| text.find('}'))
        .flatten()
        .map_or_else(|| escape_sequence_length(text) as usize, |end| end + 1)
}

fn string_split(
    text: &str,
    start: usize,
    used_columns: u32,
    column_limit: u32,
    tab_width: u32,
) -> Option<Split> {
    let bytes = text.as_bytes();
    if column_limit <= used_columns {
        return None;
    }
    let max_split = column_limit - used_columns;
    let mut space_offset = 0;
    let mut slash_offset = 0;
    let mut word_start_offset = 0;
    let mut split_point = 0;
    let mut chars = 0_u32;
    loop {
        let position = start + split_point;
        let first = *bytes.get(position)?;
        let advance;
        if first == b'\\' {
            advance = escape_length(text.get(position..)?);
            chars = chars.wrapping_add(saturate(advance));
        } else {
            advance = code_point_num_bytes(first) as usize;
            chars = chars.wrapping_add(byte_range_width(
                text,
                position,
                position + advance,
                used_columns.wrapping_add(chars),
                tab_width,
            ));
        }
        if chars > max_split || bytes.len() - position <= advance {
            break;
        }
        if is_blank(first) {
            space_offset = split_point;
        }
        if first == b'/' {
            slash_offset = split_point;
        }
        if advance == 1 && !first.is_ascii_alphanumeric() {
            word_start_offset = split_point;
        }
        split_point += advance;
    }

    let mut offset = if space_offset != 0 {
        space_offset + 1
    } else if slash_offset != 0 {
        slash_offset + 1
    } else if word_start_offset != 0 {
        word_start_offset + 1
    } else if split_point != 0 {
        split_point
    } else {
        return None;
    };
    while !text.is_char_boundary(start + offset) {
        offset += 1;
    }
    Some(Split::new(saturate(offset), 0))
}

pub fn switches_formatting(tok: &FormatToken<'_>) -> bool {
    let content = trim_start(tail(tok.text.get(), 2));
    content.starts_with("clang-format on") || content.starts_with("clang-format off")
}

pub fn matches_comment_pragma(tok: &FormatToken<'_>, comment_pragmas: &PosixRegex) -> bool {
    comment_pragmas.is_match(tail(tok.text.get(), 2))
}

fn may_reflow_content(content: &str) -> bool {
    let content = trim_blanks(content);
    let bytes = content.as_bytes();
    let [first, second, ..] = bytes else {
        return false;
    };
    if content.ends_with('\\') {
        return false;
    }
    if SPECIAL_PREFIXES
        .iter()
        .any(|prefix| content.starts_with(prefix))
        || numbered_list_item(bytes).is_some_and(|rest| rest.first() == Some(&b' '))
    {
        return false;
    }
    !first.is_ascii_punctuation() || !second.is_ascii_punctuation()
}

pub enum BreakableToken<'a, 's> {
    StringLiteral(BreakableStringLiteral<'a, 's>),
    BlockComment(BreakableBlockComment<'a, 's>),
    LineCommentSection(BreakableLineCommentSection<'a, 's>),
}

impl<'a> BreakableToken<'a, '_> {
    pub fn line_count(&self) -> u32 {
        match self {
            Self::StringLiteral(_) => 1,
            Self::BlockComment(token) => saturate(token.lines.len()),
            Self::LineCommentSection(token) => saturate(token.lines.len()),
        }
    }

    pub fn range_length(
        &self,
        line_index: u32,
        offset: u32,
        length: u32,
        start_column: u32,
    ) -> u32 {
        match self {
            Self::StringLiteral(_) => 0,
            Self::BlockComment(token) => {
                token.range_length(line_index as usize, offset, length, start_column)
            }
            Self::LineCommentSection(token) => {
                token.range_length(line_index as usize, offset, length, start_column)
            }
        }
    }

    pub fn remaining_length(&self, line_index: u32, offset: u32, start_column: u32) -> u32 {
        match self {
            Self::StringLiteral(token) => token.remaining_length(offset, start_column),
            Self::BlockComment(token) => {
                token.remaining_length(line_index as usize, offset, start_column)
            }
            Self::LineCommentSection(token) => {
                token.range_length(line_index as usize, offset, u32::MAX, start_column)
            }
        }
    }

    pub fn content_start_column(&self, line_index: u32, after_break: bool) -> u32 {
        match self {
            Self::StringLiteral(token) => token.content_start_column(),
            Self::BlockComment(token) => {
                token.content_start_column(line_index as usize, after_break)
            }
            Self::LineCommentSection(token) => token
                .lines
                .get(line_index as usize)
                .map_or(0, |line| line.content_column.cast_unsigned()),
        }
    }

    pub fn split(
        &self,
        line_index: u32,
        tail_offset: u32,
        column_limit: u32,
        content_start_column: u32,
        comment_pragmas: &PosixRegex,
    ) -> Option<Split> {
        match self {
            Self::StringLiteral(token) => {
                token.split(tail_offset, column_limit, content_start_column)
            }
            Self::BlockComment(token) => token.split(
                line_index as usize,
                tail_offset,
                column_limit,
                content_start_column,
                comment_pragmas,
            ),
            Self::LineCommentSection(token) => token.split(
                line_index as usize,
                tail_offset,
                column_limit,
                content_start_column,
                comment_pragmas,
            ),
        }
    }

    pub fn insert_break(
        &self,
        line_index: u32,
        tail_offset: u32,
        split: Split,
        whitespaces: &WhitespaceManager<'a, '_>,
    ) {
        match self {
            Self::StringLiteral(token) => token.insert_break(tail_offset, split, whitespaces),
            Self::BlockComment(token) => {
                token.insert_break(line_index as usize, tail_offset, split, whitespaces);
            }
            Self::LineCommentSection(token) => {
                token.insert_break(line_index as usize, tail_offset, split, whitespaces);
            }
        }
    }

    pub fn compress_whitespace(
        &self,
        line_index: u32,
        tail_offset: u32,
        split: Split,
        whitespaces: &WhitespaceManager<'a, '_>,
    ) {
        let index = line_index as usize;
        let found = match self {
            Self::StringLiteral(_) => None,
            Self::BlockComment(token) => {
                token.lines.get(index).map(|line| (token.tok, line.content))
            }
            Self::LineCommentSection(token) => {
                token.lines.get(index).map(|line| (line.tok, line.content))
            }
        };
        let Some((tok, content)) = found else {
            return;
        };
        whitespaces.replace_whitespace_in_token(
            tok,
            saturate(content.skip(tail_offset as usize).start).wrapping_add(split.offset),
            split.length,
            "",
            "",
            false,
            0,
            1,
        );
    }

    pub const fn supports_reflow(&self) -> bool {
        !matches!(self, Self::StringLiteral(_))
    }

    pub fn reflow_split(&self, line_index: u32, comment_pragmas: &PosixRegex) -> Option<Split> {
        let line_index = line_index as usize;
        let (may_reflow, content) = match self {
            Self::StringLiteral(_) => return None,
            Self::BlockComment(token) => (
                token.may_reflow(line_index, comment_pragmas),
                token.content(line_index),
            ),
            Self::LineCommentSection(token) => (
                token.may_reflow(line_index, comment_pragmas),
                token.lines.get(line_index)?.content(),
            ),
        };
        may_reflow.then(|| Split::new(0, first_non_blank(content.as_bytes()).map_or(0, saturate)))
    }

    pub fn reflow(&self, line_index: u32, whitespaces: &WhitespaceManager<'a, '_>) {
        match self {
            Self::StringLiteral(_) => {}
            Self::BlockComment(token) => token.reflow(line_index as usize, whitespaces),
            Self::LineCommentSection(token) => token.reflow(line_index as usize, whitespaces),
        }
    }

    pub fn adapt_start_of_line(&self, line_index: u32, whitespaces: &WhitespaceManager<'a, '_>) {
        match self {
            Self::StringLiteral(_) => {}
            Self::BlockComment(token) => {
                token.adapt_start_of_line(line_index as usize, whitespaces);
            }
            Self::LineCommentSection(token) => {
                token.adapt_start_of_line(line_index as usize, whitespaces);
            }
        }
    }

    pub fn update_next_token(&self, state: &mut LineState<'a>) {
        if let Self::LineCommentSection(token) = self
            && let Some(last) = token.last_line_tok
        {
            state.next_token = last.nxt();
        }
    }
}

pub struct BreakableStringLiteral<'a, 's> {
    tok: Tok<'a>,
    in_pp_directive: bool,
    style: &'s FormatStyle,
    start_column: u32,
    prefix: &'static str,
    postfix: &'static str,
    line: &'a str,
    is_plain: bool,
    unbreakable_tail_length: u32,
}

impl<'a, 's> BreakableStringLiteral<'a, 's> {
    pub fn new(
        tok: Tok<'a>,
        start_column: u32,
        prefix: &'static str,
        postfix: &'static str,
        unbreakable_tail_length: u32,
        in_pp_directive: bool,
        style: &'s FormatStyle,
    ) -> Self {
        let text = tok.text.get();
        let line = text
            .get(prefix.len()..text.len().saturating_sub(postfix.len()))
            .unwrap_or("");
        Self {
            tok,
            in_pp_directive,
            style,
            start_column,
            prefix,
            postfix,
            line,
            is_plain: line.bytes().all(|byte| matches!(byte, b' '..=b'~')),
            unbreakable_tail_length,
        }
    }

    fn remaining_length(&self, offset: u32, start_column: u32) -> u32 {
        let rest = tail(self.line, offset as usize);
        let width = if self.is_plain {
            saturate(rest.len())
        } else {
            column_width_with_tabs(rest, start_column, self.style.tab_width)
        };
        self.unbreakable_tail_length
            .wrapping_add(saturate(self.postfix.len()))
            .wrapping_add(width)
    }

    fn content_start_column(&self) -> u32 {
        self.start_column.wrapping_add(saturate(self.prefix.len()))
    }

    fn split(
        &self,
        tail_offset: u32,
        column_limit: u32,
        content_start_column: u32,
    ) -> Option<Split> {
        string_split(
            self.line,
            tail_offset as usize,
            content_start_column,
            column_limit.wrapping_sub(saturate(self.postfix.len())),
            self.style.tab_width,
        )
    }

    fn insert_break(
        &self,
        tail_offset: u32,
        split: Split,
        whitespaces: &WhitespaceManager<'a, '_>,
    ) {
        whitespaces.replace_whitespace_in_token(
            self.tok,
            saturate(self.prefix.len())
                .wrapping_add(tail_offset)
                .wrapping_add(split.offset),
            split.length,
            self.postfix,
            self.prefix,
            self.in_pp_directive,
            1,
            self.start_column.cast_signed(),
        );
    }
}

#[derive(Clone, Copy, Default)]
struct BlockCommentLine {
    line: Span,
    content: Span,
    content_column: i32,
}

pub struct BreakableBlockComment<'a, 's> {
    tok: Tok<'a>,
    text: &'a str,
    in_pp_directive: bool,
    style: &'s FormatStyle,
    lines: Vec<BlockCommentLine>,
    indent_at_line_break: u32,
    last_line_needs_decoration: bool,
    decoration: &'static str,
    unbreakable_tail_length: u32,
}

impl<'a, 's> BreakableBlockComment<'a, 's> {
    pub fn new(
        tok: Tok<'a>,
        start_column: u32,
        original_start_column: u32,
        first_in_line: bool,
        in_pp_directive: bool,
        style: &'s FormatStyle,
        use_crlf: bool,
    ) -> Self {
        let text = tok.text.get();
        let inner = text.get(2..text.len().saturating_sub(2)).unwrap_or("");
        let separator = if use_crlf { "\r\n" } else { "\n" };
        let mut lines = Vec::new();
        let mut start = 2;
        for line in inner.split(separator) {
            let span = Span::new(start, start + line.len());
            lines.push(BlockCommentLine {
                line: span,
                content: span,
                content_column: 0,
            });
            start = span.end + separator.len();
        }
        let mut comment = Self {
            tok,
            text,
            in_pp_directive,
            style,
            lines,
            indent_at_line_break: 0,
            last_line_needs_decoration: true,
            decoration: DECORATION,
            unbreakable_tail_length: tok.unbreakable_tail_length.get(),
        };
        let indent_delta = start_column
            .wrapping_sub(original_start_column)
            .cast_signed();
        if let Some(first) = comment.lines.first_mut() {
            first.content_column = start_column.wrapping_add(2).cast_signed();
        }
        for index in 1..comment.lines.len() {
            comment.adjust_whitespace(index, indent_delta);
        }
        comment.compute_decoration(start_column, first_in_line);
        comment
    }

    fn compute_decoration(&mut self, start_column: u32, first_in_line: bool) {
        let count = self.lines.len();
        let mut decoration_column = start_column.wrapping_add(1);
        if let Some(second) = self.lines.get(1)
            && second.content.of(self.text).starts_with("**")
            && second.content_column.cast_unsigned() == start_column
        {
            decoration_column = start_column;
        }

        let mut decoration = if count == 1 && !first_in_line {
            ""
        } else {
            DECORATION
        };
        for (index, line) in self.lines.iter().enumerate().skip(1) {
            if decoration.is_empty() {
                break;
            }
            let text = line.content.of(self.text);
            if index + 1 == count {
                if text.is_empty() {
                    break;
                }
            } else if !text.is_empty() && decoration.starts_with(text) {
                continue;
            }
            while !text.starts_with(decoration)
                && let Some((shorter, _)) = decoration.split_at_checked(decoration.len() - 1)
            {
                decoration = shorter;
            }
        }
        self.decoration = decoration;

        let mut lines = self.lines.iter_mut().enumerate();
        let mut indent_at_line_break = lines
            .next()
            .map_or(0, |(_, first)| first.content_column)
            .wrapping_add(1);
        for (index, line) in lines {
            let content = line.content.of(self.text);
            if content.is_empty() {
                if index + 1 == count {
                    self.last_line_needs_decoration = false;
                    if !decoration.is_empty() {
                        line.content_column = decoration_column.cast_signed();
                    }
                } else if decoration.is_empty() {
                    line.content_column = 0;
                }
                continue;
            }
            let decoration_size = if decoration.starts_with(content) {
                content.len()
            } else {
                decoration.len()
            };
            if decoration_size != 0 {
                line.content_column = decoration_column
                    .wrapping_add(saturate(decoration_size))
                    .cast_signed();
            }
            line.content = line.content.skip(decoration_size);
            if !decoration.starts_with(line.content.of(self.text)) {
                indent_at_line_break = indent_at_line_break.min(line.content_column.max(0));
            }
        }
        self.indent_at_line_break = indent_at_line_break
            .cast_unsigned()
            .max(saturate(decoration.len()));
    }

    fn adjust_whitespace(&mut self, index: usize, indent_delta: i32) {
        let text = self.text;
        let Some([previous, current]) = index
            .checked_sub(1)
            .and_then(|before| self.lines.get_mut(before..=index))
        else {
            return;
        };
        let previous_line = previous.line.of(text).as_bytes();
        let mut end_of_previous_line = previous_line.len();
        if self.in_pp_directive && previous_line.ends_with(b"\\") {
            end_of_previous_line -= 1;
        }
        let end_of_previous_line = last_non_blank_before(previous_line, end_of_previous_line)
            .map_or(0, |position| position + 1);

        let line = current.line;
        let start_of_line = first_non_blank(line.of(text).as_bytes()).unwrap_or(line.len());
        let whitespace = Span::new(line.start, line.start + start_of_line);

        let end = previous.line.start + end_of_previous_line;
        previous.content = Span::new(
            previous.content.start,
            if end < previous.content.start {
                previous.line.end
            } else {
                end
            },
        );
        current.content = line.skip(start_of_line);
        current.content_column =
            column_width_with_tabs(whitespace.of(text), 0, self.style.tab_width)
                .cast_signed()
                .wrapping_add(indent_delta);
    }

    fn content(&self, index: usize) -> &'a str {
        self.lines
            .get(index)
            .map_or("", |line| line.content.of(self.text))
    }

    fn range_length(&self, index: usize, offset: u32, length: u32, start_column: u32) -> u32 {
        column_width_with_tabs(
            range(self.content(index), offset, length),
            start_column,
            self.style.tab_width,
        )
    }

    fn remaining_length(&self, index: usize, offset: u32, start_column: u32) -> u32 {
        let mut length = self.unbreakable_tail_length.wrapping_add(self.range_length(
            index,
            offset,
            u32::MAX,
            start_column,
        ));
        if index + 1 == self.lines.len()
            && let Some(last) = self.lines.last()
        {
            length = length.wrapping_add(2);
            let has_remaining_text = (offset as usize) < last.content.len();
            if !has_remaining_text
                && trim_start(last.line.of(self.text)).starts_with(self.decoration)
            {
                length = length.wrapping_sub(saturate(self.decoration.len()));
            }
        }
        length
    }

    fn content_start_column(&self, index: usize, after_break: bool) -> u32 {
        if after_break {
            self.indent_at_line_break
        } else {
            self.lines
                .get(index)
                .map_or(0, |line| line.content_column.max(0).cast_unsigned())
        }
    }

    fn split(
        &self,
        index: usize,
        tail_offset: u32,
        column_limit: u32,
        content_start_column: u32,
        comment_pragmas: &PosixRegex,
    ) -> Option<Split> {
        let content = self.content(index);
        if self.style.reflow_comments != ReflowCommentsStyle::Always
            || comment_pragmas.is_match(content)
        {
            return None;
        }
        comment_split(
            tail(content, tail_offset as usize),
            content_start_column,
            column_limit,
            self.style,
            self.decoration.ends_with('*'),
            None,
        )
    }

    fn insert_break(
        &self,
        index: usize,
        tail_offset: u32,
        split: Split,
        whitespaces: &WhitespaceManager<'a, '_>,
    ) {
        let Some(line) = self.lines.get(index) else {
            return;
        };
        let text = line.content.skip(tail_offset as usize);
        let mut prefix = self.decoration;
        let mut local_indent = self.indent_at_line_break;
        if index + 1 == self.lines.len() && text.len() == split.end() as usize {
            prefix = "";
            if local_indent >= 2 {
                local_indent -= 2;
            }
        }
        whitespaces.replace_whitespace_in_token(
            self.tok,
            saturate(text.start).wrapping_add(split.offset),
            split.length,
            "",
            prefix,
            self.in_pp_directive,
            1,
            local_indent
                .wrapping_sub(saturate(prefix.len()))
                .cast_signed(),
        );
    }

    fn with_previous(&self, index: usize) -> Option<(BlockCommentLine, BlockCommentLine)> {
        let previous = self.lines.get(index.checked_sub(1)?)?;
        Some((*previous, *self.lines.get(index)?))
    }

    fn reflow(&self, index: usize, whitespaces: &WhitespaceManager<'a, '_>) {
        let Some((previous, line)) = self.with_previous(index) else {
            return;
        };
        let trimmed = line.content.trim_start(self.text);
        let whitespace_offset = previous.content.end;
        whitespaces.replace_whitespace_in_token(
            self.tok,
            saturate(whitespace_offset),
            saturate(trimmed.start.saturating_sub(whitespace_offset)),
            "",
            REFLOW_PREFIX,
            self.in_pp_directive,
            0,
            0,
        );
    }

    fn adapt_start_of_line(&self, index: usize, whitespaces: &WhitespaceManager<'a, '_>) {
        let Some((previous, line)) = self.with_previous(index) else {
            return;
        };
        let mut prefix = self.decoration;
        if line.content.is_empty() {
            if index + 1 == self.lines.len() {
                if !self.last_line_needs_decoration {
                    prefix = "";
                }
            } else if !self.decoration.is_empty() {
                prefix = prefix.get(..1).unwrap_or(prefix);
            }
        } else if line.content_column == 1 {
            prefix = prefix.get(..1).unwrap_or(prefix);
        }
        let whitespace_offset = previous.content.end;
        whitespaces.replace_whitespace_in_token(
            self.tok,
            saturate(whitespace_offset),
            saturate(line.content.start.saturating_sub(whitespace_offset)),
            "",
            prefix,
            self.in_pp_directive,
            1,
            line.content_column
                .wrapping_sub_unsigned(saturate(prefix.len())),
        );
    }

    fn may_reflow(&self, index: usize, comment_pragmas: &PosixRegex) -> bool {
        if index == 0
            || self.style.reflow_comments != ReflowCommentsStyle::Always
            || self.tok.finalized.get()
            || switches_formatting(self.tok)
        {
            return false;
        }
        let Some(line) = self.lines.get(index) else {
            return false;
        };
        let content = line.content.of(self.text);
        let line = line.line.trim_start(self.text).of(self.text);
        let indent_content = line.strip_prefix('*').unwrap_or(content);
        !comment_pragmas.is_match(indent_content) && may_reflow_content(content)
    }
}

struct LineCommentLine<'a> {
    tok: Tok<'a>,
    line: Span,
    content: Span,
    content_column: i32,
    known_prefix: &'static str,
    original_spaces: u32,
    spaces: u32,
    prefix_space_change: i32,
}

impl<'a> LineCommentLine<'a> {
    fn content(&self) -> &'a str {
        self.content.of(self.tok.text.get())
    }

    fn line(&self) -> &'a str {
        self.line.of(self.tok.text.get())
    }

    fn original_prefix_len(&self) -> u32 {
        saturate(self.known_prefix.len()).wrapping_add(self.original_spaces)
    }

    fn prefix_len(&self) -> u32 {
        saturate(self.known_prefix.len()).wrapping_add(self.spaces)
    }

    fn prefix(&self) -> String {
        let mut prefix = self.known_prefix.to_owned();
        push_repeated(&mut prefix, self.spaces, ' ');
        prefix
    }
}

fn no_space_before_first_comment_char(rest: &str, token_text: &str) -> bool {
    let Some(first) = rest.chars().next() else {
        return false;
    };
    if column_width(first.encode_utf8(&mut [0; 4])) != 1 {
        return false;
    }
    if first == '#' && !token_text.starts_with('#') {
        return false;
    }
    first == '\\'
        || first.is_ascii_punctuation()
        || rest.bytes().next().is_some_and(is_horizontal_whitespace)
}

pub struct BreakableLineCommentSection<'a, 's> {
    tok: Tok<'a>,
    style: &'s FormatStyle,
    start_column: u32,
    lines: Vec<LineCommentLine<'a>>,
    last_line_tok: Option<Tok<'a>>,
}

impl<'a, 's> BreakableLineCommentSection<'a, 's> {
    pub fn new(tok: Tok<'a>, start_column: u32, style: &'s FormatStyle) -> Self {
        let mut section = Self {
            tok,
            style,
            start_column,
            lines: Vec::new(),
            last_line_tok: None,
        };
        let mut line_tok = None;
        let mut first_line_space_change = 0;
        let mut current = Some(tok);
        while let Some(current_tok) = current
            && current_tok.is(TT::LineComment)
        {
            section.last_line_tok = line_tok;
            let is_format_comment = line_tok.is_some_and(|tok: Tok<'a>| switches_formatting(tok));
            let mut start = 0;
            for line in current_tok.text.get().split('\n') {
                section.add_line(
                    current_tok,
                    Span::new(start, start + line.len()),
                    is_format_comment,
                    &mut first_line_space_change,
                );
                start += line.len() + 1;
            }
            line_tok = current_tok.nxt();
            if line_tok.is_some_and(|next| !next.continues_line_comment_section.get()) {
                break;
            }
            current = line_tok;
        }
        section
    }

    fn add_line(
        &mut self,
        tok: Tok<'a>,
        line: Span,
        is_format_comment: bool,
        first_line_space_change: &mut i32,
    ) {
        let token_text = tok.text.get();
        let minimum = self
            .style
            .spaces_in_line_comment_prefix
            .minimum
            .cast_signed();
        let maximum = self.style.spaces_in_line_comment_prefix.maximum;
        let line = line.trim_start(token_text);
        let line_text = line.of(token_text);
        let known_prefix = line_comment_known_prefix(line_text, self.style);
        let original_spaces = if known_prefix.is_empty() {
            0
        } else {
            saturate(
                line_text
                    .bytes()
                    .skip(known_prefix.len())
                    .take_while(|byte| *byte == b' ')
                    .count(),
            )
        };
        let spaces_in_prefix = original_spaces.cast_signed();
        let indent_prefix_len = known_prefix.len() + original_spaces as usize;
        let rest = tail(line_text, indent_prefix_len);
        let no_space_before_first_char = no_space_before_first_comment_char(rest, token_text);

        if self
            .lines
            .last()
            .is_none_or(|previous| previous.known_prefix != known_prefix)
        {
            *first_line_space_change =
                if spaces_in_prefix < minimum && !rest.is_empty() && !no_space_before_first_char {
                    minimum - spaces_in_prefix
                } else if original_spaces > maximum {
                    maximum.wrapping_sub(original_spaces).cast_signed()
                } else {
                    0
                };
        }

        let mut prefix_space_change = 0;
        let mut spaces = 0;
        if !rest.is_empty() {
            prefix_space_change =
                if spaces_in_prefix.wrapping_add(*first_line_space_change) < minimum {
                    minimum - spaces_in_prefix
                } else {
                    *first_line_space_change
                };
            let line_requires_leading_space = !no_space_before_first_char
                || (rest.starts_with('}') && *first_line_space_change != 0);
            let allows_space_change =
                !is_format_comment && (spaces_in_prefix != 0 || line_requires_leading_space);
            spaces = if allows_space_change {
                original_spaces.saturating_add_signed(prefix_space_change)
            } else {
                original_spaces
            };
            if spaces == 0 && original_spaces > 0 && changes_a_prefix(known_prefix, rest.as_bytes())
            {
                spaces = 1;
                prefix_space_change = 1 - original_spaces.cast_signed();
            }
        }

        let content = line.skip(indent_prefix_len);
        let trimmed = content.trim_end(token_text);
        let content = if trimmed.is_empty() { content } else { trimmed };
        let mut added = LineCommentLine {
            tok,
            line,
            content,
            content_column: 0,
            known_prefix,
            original_spaces,
            spaces,
            prefix_space_change,
        };
        added.content_column = self
            .start_column
            .wrapping_add(added.prefix_len())
            .cast_signed();
        self.lines.push(added);
    }

    fn range_length(&self, index: usize, offset: u32, length: u32, start_column: u32) -> u32 {
        let content = self.lines.get(index).map_or("", LineCommentLine::content);
        column_width_with_tabs(
            range(content, offset, length),
            start_column,
            self.style.tab_width,
        )
    }

    fn split(
        &self,
        index: usize,
        tail_offset: u32,
        column_limit: u32,
        content_start_column: u32,
        comment_pragmas: &PosixRegex,
    ) -> Option<Split> {
        let line = self.lines.get(index)?;
        let content = line.content();
        if self.style.reflow_comments != ReflowCommentsStyle::Always
            || comment_pragmas.is_match(content)
        {
            return None;
        }
        comment_split(
            tail(content, tail_offset as usize),
            content_start_column,
            column_limit,
            self.style,
            false,
            (line.spaces == 0).then_some(line.known_prefix),
        )
    }

    fn insert_break(
        &self,
        index: usize,
        tail_offset: u32,
        split: Split,
        whitespaces: &WhitespaceManager<'a, '_>,
    ) {
        let Some(line) = self.lines.get(index) else {
            return;
        };
        whitespaces.replace_whitespace_in_token(
            line.tok,
            saturate(line.content.skip(tail_offset as usize).start).wrapping_add(split.offset),
            split.length,
            "",
            &line.prefix(),
            false,
            1,
            line.content_column.wrapping_sub_unsigned(line.prefix_len()),
        );
    }

    fn previous(&self, index: usize) -> Option<&LineCommentLine<'a>> {
        self.lines.get(index.checked_sub(1)?)
    }

    fn reflow(&self, index: usize, whitespaces: &WhitespaceManager<'a, '_>) {
        let Some(line) = self.lines.get(index) else {
            return;
        };
        if let Some(previous) = self.previous(index) {
            if line.tok.same(previous.tok) {
                let offset = previous.line.end;
                whitespaces.replace_whitespace_in_token(
                    line.tok,
                    saturate(offset),
                    saturate(line.line.start.saturating_sub(offset)),
                    "",
                    "",
                    false,
                    0,
                    0,
                );
            } else {
                whitespaces.replace_whitespace(line.tok, 0, 0, self.start_column, None, false, 0);
            }
        }
        whitespaces.replace_whitespace_in_token(
            line.tok,
            saturate(line.line.start),
            saturate(line.content.start.saturating_sub(line.line.start)),
            "",
            REFLOW_PREFIX,
            false,
            0,
            0,
        );
    }

    fn adapt_start_of_line(&self, index: usize, whitespaces: &WhitespaceManager<'a, '_>) {
        let Some(line) = self.lines.get(index) else {
            return;
        };
        if self
            .previous(index)
            .is_some_and(|previous| !line.tok.same(previous.tok))
        {
            let line_column = line
                .content_column
                .cast_unsigned()
                .wrapping_sub(saturate(line.content.start.saturating_sub(line.line.start)))
                .wrapping_add(line.original_prefix_len())
                .wrapping_sub(line.prefix_len());
            let aligned_to = (self.tok.newlines_before.get() == 0).then_some(self.tok);
            whitespaces.replace_whitespace(
                line.tok,
                1,
                line_column,
                line_column,
                aligned_to,
                false,
                self.start_column,
            );
        }
        if line.original_spaces != line.spaces {
            let spaces_to_remove = line.prefix_space_change.min(0).unsigned_abs();
            let spaces_to_add = line.prefix_space_change.max(0);
            let offset = line.original_prefix_len().wrapping_sub(spaces_to_remove);
            let end = offset.wrapping_add(spaces_to_remove);
            if line
                .tok
                .text
                .get()
                .get(offset as usize..end as usize)
                .is_none()
            {
                return;
            }
            whitespaces.replace_whitespace_in_token(
                line.tok,
                offset,
                spaces_to_remove,
                "",
                "",
                false,
                0,
                spaces_to_add,
            );
        }
    }

    fn may_reflow(&self, index: usize, comment_pragmas: &PosixRegex) -> bool {
        let (Some(line), Some(previous)) = (self.lines.get(index), self.previous(index)) else {
            return false;
        };
        if line.known_prefix != previous.known_prefix
            || line.original_spaces != previous.original_spaces
            || self.style.reflow_comments != ReflowCommentsStyle::Always
            || self.tok.finalized.get()
            || switches_formatting(line.tok)
            || !line.tok.same(previous.tok) && line.tok.ws_start.get() > previous.tok.end_loc()
        {
            return false;
        }
        let content = line.content();
        let indent_content = line.line().strip_prefix("//").unwrap_or(content);
        !comment_pragmas.is_match(indent_content) && may_reflow_content(content)
    }
}

#[cfg(test)]
mod tests {
    use super::string_split;
    use crate::presets::llvm_style;
    use crate::style::LanguageKind;
    use crate::tool::format_with_style;

    #[test]
    fn splits_strings_between_characters() {
        for text in [
            "\\\u{e9}\\\u{4e2d}\\\u{1f600}",
            "\u{4e2d}\u{6587}\\x4\u{e9}\\u12\u{e9}\\7\u{e9}",
            "a \u{e9}/\u{e9} b\\",
            "\u{1f600}\u{301}\u{200b}\t\u{e9}",
        ] {
            for limit in 0..24 {
                for start in (0..text.len()).filter(|start| text.is_char_boundary(*start)) {
                    let split = string_split(text, start, 0, limit, 8);
                    let end = split.map_or(0, |split| split.offset as usize);
                    assert!(text.is_char_boundary(start + end), "{text} {start} {limit}");
                }
            }
        }
    }

    #[test]
    fn keeps_wide_characters_whole_at_every_width() {
        let code = concat!(
            "const char *s = \"\\\u{e9} \u{4e2d}\u{6587}\u{5b57}/\u{1f600}\\n\u{e9}\\\u{4e2d}\";\n",
            "/* \u{4e2d}\u{6587} \u{e9}\u{e9}\\\u{1f600} \u{4e2d}\n * \u{e9} \u{3000}\u{6587} */\n",
            "// \u{4e2d}\u{6587}\\\u{e9} \u{1f600}\u{1f600} \u{e9}\n//\u{e9}\u{a0}\u{e9}\n",
            "int a;\n",
        );
        let letters = |text: &str| -> String {
            text.chars()
                .filter(|c| !c.is_ascii() || c.is_ascii_alphanumeric())
                .collect()
        };
        let mut style = llvm_style(LanguageKind::Cpp);
        for limit in 1..60 {
            style.column_limit = limit;
            let formatted = format_with_style(&style, code, "a.cpp").unwrap();
            assert_eq!(letters(&formatted), letters(code), "{limit}");
        }
    }
}
