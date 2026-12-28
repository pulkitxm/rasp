/*! The YAML reader and writer behind the style files, ported from
`llvm/lib/Support/YAMLParser.cpp`, `llvm/lib/Support/YAMLTraits.cpp` and
`llvm/lib/Support/SourceMgr.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::collections::VecDeque;
use std::fmt::Write as _;

use rustc_hash::FxHashMap;

use crate::kinds::Kind;
use crate::style::{LanguageKind, Words};

const MAX_DEPTH: u32 = 200;

const PUNCTUATORS: [Kind; 57] = [
    Kind::LSquare,
    Kind::RSquare,
    Kind::LParen,
    Kind::RParen,
    Kind::LBrace,
    Kind::RBrace,
    Kind::Period,
    Kind::Ellipsis,
    Kind::Amp,
    Kind::Ampamp,
    Kind::Ampequal,
    Kind::Star,
    Kind::Starequal,
    Kind::Plus,
    Kind::Plusplus,
    Kind::Plusequal,
    Kind::Minus,
    Kind::Arrow,
    Kind::Minusminus,
    Kind::Minusequal,
    Kind::Tilde,
    Kind::Exclaim,
    Kind::Exclaimequal,
    Kind::Slash,
    Kind::Slashequal,
    Kind::Percent,
    Kind::Percentequal,
    Kind::Less,
    Kind::Lessless,
    Kind::Lessequal,
    Kind::Lesslessequal,
    Kind::Spaceship,
    Kind::Greater,
    Kind::Greatergreater,
    Kind::Greaterequal,
    Kind::Greatergreaterequal,
    Kind::Caret,
    Kind::Caretcaret,
    Kind::Caretequal,
    Kind::Pipe,
    Kind::Pipepipe,
    Kind::Pipeequal,
    Kind::Question,
    Kind::Colon,
    Kind::Semi,
    Kind::Equal,
    Kind::Equalequal,
    Kind::Comma,
    Kind::Hash,
    Kind::Hashhash,
    Kind::Hashat,
    Kind::Periodstar,
    Kind::Arrowstar,
    Kind::Coloncolon,
    Kind::At,
    Kind::Lesslessless,
    Kind::Greatergreatergreater,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TokenKind {
    #[default]
    Error,
    StreamStart,
    StreamEnd,
    VersionDirective,
    TagDirective,
    DocumentStart,
    DocumentEnd,
    BlockEntry,
    BlockEnd,
    BlockSequenceStart,
    BlockMappingStart,
    FlowEntry,
    FlowSequenceStart,
    FlowSequenceEnd,
    FlowMappingStart,
    FlowMappingEnd,
    Key,
    Value,
    Scalar,
    BlockScalar,
    Alias,
    Anchor,
    Tag,
}

#[derive(Debug, Clone, Default)]
struct Token {
    kind: TokenKind,
    start: Option<usize>,
    end: usize,
    value: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
struct SimpleKey {
    token: u64,
    start: Option<usize>,
    end: usize,
    column: u32,
    line: u32,
    flow_level: u32,
}

fn decode_utf8(bytes: &[u8]) -> (u32, usize) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    let len = match first {
        0..=0x7F => return (u32::from(first), 1),
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => return (0, 0),
    };
    bytes
        .get(..len)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|text| text.chars().next())
        .map_or((0, 0), |c| (u32::from(c), len))
}

fn push_code_point(value: u32, out: &mut Vec<u8>) {
    let mut push = |bits: u32| out.push(u8::try_from(bits & 0xFF).unwrap_or(0));
    if value <= 0x7F {
        push(value);
    } else if value <= 0x7FF {
        push(0xC0 | (value >> 6));
        push(0x80 | (value & 0x3F));
    } else if value <= 0xFFFF {
        push(0xE0 | (value >> 12));
        push(0x80 | ((value >> 6) & 0x3F));
        push(0x80 | (value & 0x3F));
    } else if value <= 0x0010_FFFF {
        push(0xF0 | (value >> 18));
        push(0x80 | ((value >> 12) & 0x3F));
        push(0x80 | ((value >> 6) & 0x3F));
        push(0x80 | (value & 0x3F));
    }
}

fn format_message(
    buffer: &[u8],
    name: &str,
    location: Option<usize>,
    kind: &str,
    message: &str,
    range: Option<(usize, usize)>,
) -> String {
    let Some(location) = location else {
        return format!("<unknown>:0: {kind}: {message}\n");
    };
    let (before, after) = buffer.split_at_checked(location).unwrap_or((buffer, &[]));
    let is_break = |byte: &u8| matches!(byte, b'\n' | b'\r');
    let line_start = before
        .iter()
        .rposition(is_break)
        .map_or(0, |position| position + 1);
    let line_end = after
        .iter()
        .position(is_break)
        .map_or(buffer.len(), |position| before.len() + position);
    let line = buffer.get(line_start..line_end).unwrap_or_default();
    let line_number = before.split(|&byte| byte == b'\n').count();
    let column = before.iter().rev().take_while(|&&b| b != b'\n').count();
    let name = if name == "-" { "<stdin>" } else { name };
    let mut out = format!("{name}:{line_number}:{}: {kind}: {message}\n", column + 1);
    push_source_line(line, &mut out);
    if !line.is_ascii() {
        return out;
    }
    let mut caret = vec![b' '; line.len() + 1];
    if let Some((start, end)) = range
        && start <= line_end
        && end >= line_start
    {
        let from = start.max(line_start) - line_start;
        let to = end.min(line_end) - line_start;
        for byte in caret.iter_mut().take(to).skip(from) {
            *byte = b'~';
        }
    }
    let position = column.min(line.len());
    if let Some(place) = caret.get_mut(position) {
        *place = b'^';
    }
    while caret.last() == Some(&b' ') {
        caret.pop();
    }
    let mut width = 0;
    for (index, &byte) in caret.iter().enumerate() {
        out.push(char::from(byte));
        width += 1;
        if line.get(index) == Some(&b'\t') {
            while width % 8 != 0 {
                out.push(char::from(byte));
                width += 1;
            }
        }
    }
    out.push('\n');
    out
}

fn push_source_line(line: &[u8], out: &mut String) {
    let mut width = 0;
    for (index, part) in line.split(|&byte| byte == b'\t').enumerate() {
        if index > 0 {
            out.push(' ');
            width += 1;
            while width % 8 != 0 {
                out.push(' ');
                width += 1;
            }
        }
        out.push_str(&String::from_utf8_lossy(part));
        width += part.len();
    }
    out.push('\n');
}

struct Scanner<'a> {
    buffer: &'a [u8],
    name: &'a str,
    current: usize,
    indent: i32,
    column: u32,
    line: u32,
    flow_level: u32,
    is_start_of_stream: bool,
    is_simple_key_allowed: bool,
    is_adjacent_value_allowed_in_flow: bool,
    failed: bool,
    error: bool,
    diagnostics: String,
    queue: VecDeque<(u64, Token)>,
    next_id: u64,
    consumed: u64,
    indents: Vec<i32>,
    simple_keys: Vec<SimpleKey>,
}

impl<'a> Scanner<'a> {
    fn new(buffer: &'a [u8], name: &'a str) -> Self {
        Self {
            buffer,
            name,
            current: 0,
            indent: -1,
            column: 0,
            line: 0,
            flow_level: 0,
            is_start_of_stream: true,
            is_simple_key_allowed: true,
            is_adjacent_value_allowed_in_flow: false,
            failed: false,
            error: false,
            diagnostics: String::new(),
            queue: VecDeque::new(),
            next_id: 0,
            consumed: 0,
            indents: Vec::new(),
            simple_keys: Vec::new(),
        }
    }

    fn print(&mut self, location: Option<usize>, message: &str, range: Option<(usize, usize)>) {
        let text = format_message(self.buffer, self.name, location, "error", message, range);
        self.diagnostics.push_str(&text);
    }

    fn set_error(&mut self, message: &str, position: Option<usize>) {
        let last = self.buffer.len().saturating_sub(1);
        self.error = true;
        if !self.failed {
            self.print(position.map(|position| position.min(last)), message, None);
        }
        self.failed = true;
    }

    fn at(&self, position: usize) -> Option<u8> {
        self.buffer.get(position).copied()
    }

    const fn is_at_end(&self) -> bool {
        self.current >= self.buffer.len()
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        self.push_token(Token {
            kind,
            start: Some(start),
            end,
            value: Vec::new(),
        });
    }

    fn push_token(&mut self, token: Token) {
        self.queue.push_back((self.next_id, token));
        self.next_id += 1;
    }

    fn insert(&mut self, index: usize, kind: TokenKind, start: Option<usize>, end: usize) {
        let token = Token {
            kind,
            start,
            end,
            value: Vec::new(),
        };
        self.queue.insert(index, (self.next_id, token));
        self.next_id += 1;
    }

    fn fill(&mut self) {
        let mut need_more = false;
        loop {
            if (self.queue.is_empty() || need_more) && !self.fetch_more_tokens() {
                self.queue.clear();
                self.simple_keys.clear();
                self.push_token(Token::default());
                return;
            }
            self.remove_stale_simple_key_candidates();
            let Some(&(front, _)) = self.queue.front() else {
                need_more = true;
                continue;
            };
            if !self.simple_keys.iter().any(|key| key.token == front) {
                return;
            }
            need_more = true;
        }
    }

    fn peek_kind(&mut self) -> TokenKind {
        self.fill();
        self.queue.front().map_or(TokenKind::Error, |(_, t)| t.kind)
    }

    fn peek_start(&mut self) -> Option<usize> {
        self.fill();
        self.queue.front().and_then(|(_, token)| token.start)
    }

    fn next(&mut self) -> Token {
        self.fill();
        self.consumed += 1;
        self.queue
            .pop_front()
            .map_or_else(Token::default, |(_, token)| token)
    }

    fn skip_nb_char(&self, position: usize) -> usize {
        match self.at(position) {
            Some(0x09 | 0x20..=0x7E) => position + 1,
            Some(byte) if byte & 0x80 != 0 => {
                let (value, len) = decode_utf8(self.buffer.get(position..).unwrap_or_default());
                let is_printable_value = matches!(
                    value,
                    0x85 | 0xA0..=0xD7FF | 0xE000..=0xFFFD | 0x1_0000..=0x10_FFFF
                );
                let printable = len != 0 && value != 0xFEFF && is_printable_value;
                if printable { position + len } else { position }
            }
            _ => position,
        }
    }

    fn skip_b_break(&self, position: usize) -> usize {
        match self.at(position) {
            Some(b'\r') if self.at(position + 1) == Some(b'\n') => position + 2,
            Some(b'\r' | b'\n') => position + 1,
            _ => position,
        }
    }

    fn skip_s_space(&self, position: usize) -> usize {
        position + usize::from(self.at(position) == Some(b' '))
    }

    fn skip_s_white(&self, position: usize) -> usize {
        position + usize::from(matches!(self.at(position), Some(b' ' | b'\t')))
    }

    fn skip_ns_char(&self, position: usize) -> usize {
        if matches!(self.at(position), Some(b' ' | b'\t')) {
            position
        } else {
            self.skip_nb_char(position)
        }
    }

    fn skip_while(&self, function: fn(&Self, usize) -> usize, mut position: usize) -> usize {
        loop {
            let next = function(self, position);
            if next == position {
                return position;
            }
            position = next;
        }
    }

    fn advance_while(&mut self, function: fn(&Self, usize) -> usize) {
        let end = self.skip_while(function, self.current);
        self.column += u32::try_from(end - self.current).unwrap_or(0);
        self.current = end;
    }

    fn scan_ns_uri_char(&mut self) {
        while let Some(byte) = self.at(self.current) {
            let hex = |offset| {
                self.at(self.current + offset)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
            };
            if (byte == b'%' && hex(1) && hex(2))
                || byte == b'-'
                || byte.is_ascii_alphabetic()
                || b"#;/?:@&=+$,_.!~*'()[]".contains(&byte)
            {
                self.skip(1);
            } else {
                break;
            }
        }
    }

    fn consume(&mut self, expected: u8) -> bool {
        let Some(byte) = self.at(self.current) else {
            return false;
        };
        if byte >= 0x80 {
            self.set_error("Cannot consume non-ascii characters", Some(self.current));
            return false;
        }
        if byte == expected {
            self.skip(1);
            return true;
        }
        false
    }

    const fn skip(&mut self, distance: u32) {
        self.current += distance as usize;
        self.column += distance;
    }

    fn is_blank_or_break(&self, position: usize) -> bool {
        matches!(self.at(position), Some(b' ' | b'\t' | b'\r' | b'\n'))
    }

    fn is_plain_safe_non_blank(&self, position: usize) -> bool {
        match self.at(position) {
            None | Some(b' ' | b'\t' | b'\r' | b'\n') => false,
            Some(b',' | b'[' | b']' | b'{' | b'}') => self.flow_level == 0,
            Some(_) => true,
        }
    }

    fn consume_line_break_if_present(&mut self) -> bool {
        let next = self.skip_b_break(self.current);
        if next == self.current {
            return false;
        }
        self.column = 0;
        self.line += 1;
        self.current = next;
        true
    }

    fn save_simple_key_candidate(&mut self, column: u32) {
        if self.is_simple_key_allowed
            && let Some((id, token)) = self.queue.back()
        {
            self.simple_keys.push(SimpleKey {
                token: *id,
                start: token.start,
                end: token.end,
                column,
                line: self.line,
                flow_level: self.flow_level,
            });
        }
    }

    fn remove_stale_simple_key_candidates(&mut self) {
        let (line, column) = (self.line, self.column);
        self.simple_keys
            .retain(|key| key.line == line && key.column + 1024 >= column);
    }

    fn remove_simple_key_candidates_on_flow_level(&mut self, level: u32) {
        if self
            .simple_keys
            .last()
            .is_some_and(|key| key.flow_level == level)
        {
            self.simple_keys.pop();
        }
    }

    fn unroll_indent(&mut self, to_column: i32) {
        if self.flow_level != 0 {
            return;
        }
        while self.indent > to_column {
            self.push(TokenKind::BlockEnd, self.current, self.current + 1);
            self.indent = self.indents.pop().unwrap_or(-1);
        }
    }

    fn roll_indent(&mut self, to_column: u32, kind: TokenKind, index: usize) {
        if self.flow_level != 0 {
            return;
        }
        let to_column = i32::try_from(to_column).unwrap_or(i32::MAX);
        if self.indent < to_column {
            self.indents.push(self.indent);
            self.indent = to_column;
            self.insert(index, kind, Some(self.current), self.current);
        }
    }

    fn skip_comment(&mut self) {
        if self.at(self.current) != Some(b'#') {
            return;
        }
        loop {
            let next = self.skip_nb_char(self.current);
            if next == self.current {
                return;
            }
            self.current = next;
            self.column += 1;
        }
    }

    fn scan_to_next_token(&mut self) {
        loop {
            while matches!(self.at(self.current), Some(b' ' | b'\t')) {
                self.skip(1);
            }
            self.skip_comment();
            let next = self.skip_b_break(self.current);
            if next == self.current {
                return;
            }
            self.current = next;
            self.line += 1;
            self.column = 0;
            if self.flow_level == 0 {
                self.is_simple_key_allowed = true;
            }
        }
    }

    fn scan_stream_start(&mut self) -> bool {
        self.is_start_of_stream = false;
        let skip = match self.buffer {
            [0, 0, 0xFE, 0xFF, ..] | [0xFF, 0xFE, 0, 0, ..] => 4,
            [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => 2,
            [0xEF, 0xBB, 0xBF, ..] => 3,
            _ => 0,
        };
        self.push(TokenKind::StreamStart, 0, skip);
        self.current += skip;
        true
    }

    fn reset_document_state(&mut self) {
        self.unroll_indent(-1);
        self.simple_keys.clear();
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = false;
    }

    fn scan_stream_end(&mut self) -> bool {
        if self.column != 0 {
            self.column = 0;
            self.line += 1;
        }
        self.reset_document_state();
        self.push(TokenKind::StreamEnd, self.current, self.current);
        true
    }

    fn scan_directive(&mut self) -> bool {
        self.reset_document_state();
        let start = self.current;
        self.consume(b'%');
        let name_start = self.current;
        self.current = self.skip_while(Self::skip_ns_char, self.current);
        let kind = match self.buffer.get(name_start..self.current) {
            Some(b"YAML") => TokenKind::VersionDirective,
            Some(b"TAG") => TokenKind::TagDirective,
            _ => {
                self.current = self.skip_while(Self::skip_s_white, self.current);
                return false;
            }
        };
        self.current = self.skip_while(Self::skip_s_white, self.current);
        self.current = self.skip_while(Self::skip_ns_char, self.current);
        if kind == TokenKind::TagDirective {
            self.current = self.skip_while(Self::skip_s_white, self.current);
            self.current = self.skip_while(Self::skip_ns_char, self.current);
        }
        self.push(kind, start, self.current);
        true
    }

    fn scan_document_indicator(&mut self, kind: TokenKind) -> bool {
        self.reset_document_state();
        self.push_punctuation(kind, 3);
        true
    }

    fn push_punctuation(&mut self, kind: TokenKind, len: u32) {
        self.push(kind, self.current, self.current + len as usize);
        self.skip(len);
    }

    fn scan_flow_collection_start(&mut self, kind: TokenKind) -> bool {
        self.push_punctuation(kind, 1);
        self.save_simple_key_candidate(self.column - 1);
        self.is_simple_key_allowed = true;
        self.is_adjacent_value_allowed_in_flow = false;
        self.flow_level += 1;
        true
    }

    fn scan_flow_collection_end(&mut self, kind: TokenKind) -> bool {
        self.remove_simple_key_candidates_on_flow_level(self.flow_level);
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = true;
        self.push_punctuation(kind, 1);
        self.flow_level = self.flow_level.saturating_sub(1);
        true
    }

    fn scan_flow_entry(&mut self) -> bool {
        self.remove_simple_key_candidates_on_flow_level(self.flow_level);
        self.is_simple_key_allowed = true;
        self.is_adjacent_value_allowed_in_flow = false;
        self.push_punctuation(TokenKind::FlowEntry, 1);
        true
    }

    fn scan_block_entry(&mut self) -> bool {
        self.roll_indent(self.column, TokenKind::BlockSequenceStart, self.queue.len());
        self.remove_simple_key_candidates_on_flow_level(self.flow_level);
        self.is_simple_key_allowed = true;
        self.is_adjacent_value_allowed_in_flow = false;
        self.push_punctuation(TokenKind::BlockEntry, 1);
        true
    }

    fn scan_key(&mut self) -> bool {
        self.roll_indent(self.column, TokenKind::BlockMappingStart, self.queue.len());
        self.remove_simple_key_candidates_on_flow_level(self.flow_level);
        self.is_simple_key_allowed = self.flow_level == 0;
        self.is_adjacent_value_allowed_in_flow = false;
        self.push_punctuation(TokenKind::Key, 1);
        true
    }

    fn scan_value(&mut self) -> bool {
        if let Some(key) = self.simple_keys.pop() {
            let Some(index) = self.queue.iter().position(|(id, _)| *id == key.token) else {
                self.failed = true;
                return false;
            };
            self.insert(index, TokenKind::Key, key.start, key.end);
            self.roll_indent(key.column, TokenKind::BlockMappingStart, index);
            self.is_simple_key_allowed = false;
        } else {
            self.roll_indent(self.column, TokenKind::BlockMappingStart, self.queue.len());
            self.is_simple_key_allowed = self.flow_level == 0;
        }
        self.is_adjacent_value_allowed_in_flow = false;
        self.push_punctuation(TokenKind::Value, 1);
        true
    }

    fn scan_flow_scalar(&mut self, is_double_quoted: bool) -> bool {
        let start = self.current;
        let column = self.column;
        if is_double_quoted {
            loop {
                self.current += 1;
                while self.at(self.current).is_some_and(|byte| byte != b'"') {
                    self.current += 1;
                }
                if self.is_at_end() {
                    break;
                }
                let backslashes = self
                    .buffer
                    .get(start + 1..self.current)
                    .unwrap_or_default()
                    .iter()
                    .rev()
                    .take_while(|&&byte| byte == b'\\')
                    .count();
                if backslashes % 2 == 0 {
                    break;
                }
            }
        } else {
            self.skip(1);
            while let Some(byte) = self.at(self.current) {
                if byte == b'\'' {
                    if self.at(self.current + 1) != Some(b'\'') {
                        break;
                    }
                    self.skip(2);
                    continue;
                }
                let next = self.skip_nb_char(self.current);
                if next == self.current {
                    let next = self.skip_b_break(self.current);
                    if next == self.current {
                        break;
                    }
                    self.current = next;
                    self.column = 0;
                    self.line += 1;
                } else {
                    if next == self.buffer.len() {
                        break;
                    }
                    self.current = next;
                    self.column += 1;
                }
            }
        }
        if self.is_at_end() {
            self.set_error("Expected quote at end of scalar", Some(self.current));
            return false;
        }
        self.skip(1);
        self.push(TokenKind::Scalar, start, self.current);
        self.save_simple_key_candidate(column);
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = true;
        true
    }

    fn scan_plain_scalar(&mut self) -> bool {
        let start = self.current;
        let column = self.column;
        let mut leading_blanks = false;
        let indent = u32::try_from(self.indent + 1).unwrap_or(0);
        while let Some(byte) = self.at(self.current) {
            if byte == b'#' {
                break;
            }
            while let Some(byte) = self.at(self.current) {
                let probe = self.current + usize::from(byte == b':');
                if !self.is_plain_safe_non_blank(probe) {
                    break;
                }
                let next = self.skip_nb_char(self.current);
                if next == self.current {
                    break;
                }
                self.current = next;
                self.column += 1;
            }
            if !self.is_blank_or_break(self.current) {
                break;
            }
            let mut position = self.current;
            while self.is_blank_or_break(position) {
                let next = self.skip_s_white(position);
                if next == position {
                    leading_blanks = true;
                    position = self.skip_b_break(position);
                    self.column = 0;
                    self.line += 1;
                } else {
                    if leading_blanks && self.column < indent && self.at(position) == Some(b'\t') {
                        self.set_error(
                            "Found invalid tab character in indentation",
                            Some(position),
                        );
                        return false;
                    }
                    position = next;
                    self.column += 1;
                }
            }
            if self.flow_level == 0 && self.column < indent {
                break;
            }
            self.current = position;
        }
        if start == self.current {
            self.set_error("Got empty plain scalar", Some(start));
            return false;
        }
        self.push(TokenKind::Scalar, start, self.current);
        self.save_simple_key_candidate(column);
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = false;
        true
    }

    fn scan_alias_or_anchor(&mut self, kind: TokenKind) -> bool {
        let start = self.current;
        let column = self.column;
        self.skip(1);
        while let Some(byte) = self.at(self.current) {
            if matches!(byte, b'[' | b']' | b'{' | b'}' | b',' | b':') {
                break;
            }
            let next = self.skip_ns_char(self.current);
            if next == self.current {
                break;
            }
            self.current = next;
            self.column += 1;
        }
        if start + 1 == self.current {
            self.set_error("Got empty alias or anchor", Some(start));
            return false;
        }
        self.push(kind, start, self.current);
        self.save_simple_key_candidate(column);
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = false;
        true
    }

    fn scan_block_chomping_indicator(&mut self) -> u8 {
        match self.at(self.current) {
            Some(byte @ (b'+' | b'-')) => {
                self.skip(1);
                byte
            }
            _ => b' ',
        }
    }

    fn find_block_scalar_indent(
        &mut self,
        exit_indent: u32,
        line_breaks: &mut usize,
    ) -> Result<Option<u32>, ()> {
        let mut longest = 0;
        let mut longest_line = 0;
        loop {
            self.advance_while(Self::skip_s_space);
            if self.skip_nb_char(self.current) != self.current {
                if self.column <= exit_indent {
                    return Ok(None);
                }
                if longest > self.column {
                    self.set_error(
                        "Leading all-spaces line must be smaller than the block indent",
                        Some(longest_line),
                    );
                    return Err(());
                }
                return Ok(Some(self.column));
            }
            if self.skip_b_break(self.current) != self.current && self.column > longest {
                longest = self.column;
                longest_line = self.current;
            }
            if self.is_at_end() || !self.consume_line_break_if_present() {
                return Ok(None);
            }
            *line_breaks += 1;
        }
    }

    fn scan_block_scalar_indent(&mut self, indent: u32, exit_indent: u32) -> Result<bool, ()> {
        while self.column < indent && self.at(self.current) == Some(b' ') {
            self.skip(1);
        }
        if self.skip_nb_char(self.current) == self.current {
            return Ok(false);
        }
        if self.column <= exit_indent {
            return Ok(true);
        }
        if self.column < indent {
            if self.at(self.current) == Some(b'#') {
                return Ok(true);
            }
            self.set_error(
                "A text line is less indented than the block scalar",
                Some(self.current),
            );
            return Err(());
        }
        Ok(false)
    }

    fn scan_block_scalar(&mut self) -> bool {
        let is_folded = self.at(self.current) == Some(b'>');
        self.skip(1);
        let header = self.current;
        let mut chomping = self.scan_block_chomping_indicator();
        let mut indent = 0;
        if let Some(byte @ b'1'..=b'9') = self.at(self.current) {
            indent = u32::from(byte - b'0');
            self.skip(1);
        }
        if chomping == b' ' {
            chomping = self.scan_block_chomping_indicator();
        }
        self.current = self.skip_while(Self::skip_s_white, self.current);
        self.skip_comment();
        if self.is_at_end() {
            self.push(TokenKind::BlockScalar, header, self.current);
            return true;
        }
        if !self.consume_line_break_if_present() {
            self.set_error(
                "Expected a line break after block scalar header",
                Some(self.current),
            );
            return false;
        }

        let start = self.current;
        let exit_indent = u32::try_from(self.indent).unwrap_or(0);
        let mut line_breaks = 0;
        let mut is_done = false;
        if indent == 0 {
            match self.find_block_scalar_indent(exit_indent, &mut line_breaks) {
                Ok(Some(found)) => indent = found,
                Ok(None) => is_done = true,
                Err(()) => return false,
            }
        }
        let is_blank = |text: &[u8]| {
            text.iter()
                .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        };
        let mut text = Vec::new();
        loop {
            if is_done {
                break;
            }
            match self.scan_block_scalar_indent(indent, exit_indent) {
                Ok(true) => break,
                Ok(false) => {}
                Err(()) => return false,
            }
            let line_start = self.current;
            self.advance_while(Self::skip_nb_char);
            if line_start != self.current
                && let Some(line) = self.buffer.get(line_start..self.current)
            {
                if line_breaks > 0 && is_folded && !is_blank(&text) {
                    if line_breaks == 1 {
                        text.push(if is_blank(line) { b'\n' } else { b' ' });
                    }
                    line_breaks -= 1;
                }
                text.resize(text.len() + line_breaks, b'\n');
                text.extend_from_slice(line);
                line_breaks = 0;
            }
            if self.is_at_end() || !self.consume_line_break_if_present() {
                break;
            }
            line_breaks += 1;
        }
        if self.is_at_end() && line_breaks == 0 {
            line_breaks = 1;
        }
        let chomped = match chomping {
            b'-' => 0,
            b'+' => line_breaks,
            _ => usize::from(!text.is_empty()),
        };
        text.resize(text.len() + chomped, b'\n');
        if self.flow_level == 0 {
            self.is_simple_key_allowed = true;
        }
        self.is_adjacent_value_allowed_in_flow = false;
        self.push_token(Token {
            kind: TokenKind::BlockScalar,
            start: Some(start),
            end: self.current,
            value: text,
        });
        true
    }

    fn scan_tag(&mut self) -> bool {
        let start = self.current;
        let column = self.column;
        self.skip(1);
        if self.is_at_end() || self.is_blank_or_break(self.current) {
        } else if self.at(self.current) == Some(b'<') {
            self.skip(1);
            self.scan_ns_uri_char();
            if !self.consume(b'>') {
                return false;
            }
        } else {
            self.current = self.skip_while(Self::skip_ns_char, self.current);
        }
        self.push(TokenKind::Tag, start, self.current);
        self.save_simple_key_candidate(column);
        self.is_simple_key_allowed = false;
        self.is_adjacent_value_allowed_in_flow = false;
        true
    }

    fn is_document_indicator(&self, indicator: &[u8]) -> bool {
        self.column == 0
            && self
                .buffer
                .get(self.current..)
                .is_some_and(|rest| rest.starts_with(indicator))
            && (self.current + 3 == self.buffer.len() || self.is_blank_or_break(self.current + 3))
    }

    fn fetch_more_tokens(&mut self) -> bool {
        if self.is_start_of_stream {
            return self.scan_stream_start();
        }
        self.scan_to_next_token();
        let Some(byte) = self.at(self.current) else {
            return self.scan_stream_end();
        };
        self.remove_stale_simple_key_candidates();
        self.unroll_indent(i32::try_from(self.column).unwrap_or(i32::MAX));

        if self.column == 0 && byte == b'%' {
            return self.scan_directive();
        }
        if self.is_document_indicator(b"---") {
            return self.scan_document_indicator(TokenKind::DocumentStart);
        }
        if self.is_document_indicator(b"...") {
            return self.scan_document_indicator(TokenKind::DocumentEnd);
        }
        let next = self.current + 1;
        let blank_follows = next == self.buffer.len() || self.is_blank_or_break(next);
        match byte {
            b'[' => return self.scan_flow_collection_start(TokenKind::FlowSequenceStart),
            b'{' => return self.scan_flow_collection_start(TokenKind::FlowMappingStart),
            b']' => return self.scan_flow_collection_end(TokenKind::FlowSequenceEnd),
            b'}' => return self.scan_flow_collection_end(TokenKind::FlowMappingEnd),
            b',' => return self.scan_flow_entry(),
            b'-' if blank_follows => return self.scan_block_entry(),
            b'?' if blank_follows => return self.scan_key(),
            b':' if !self.is_plain_safe_non_blank(next)
                || self.is_adjacent_value_allowed_in_flow =>
            {
                return self.scan_value();
            }
            b'*' => return self.scan_alias_or_anchor(TokenKind::Alias),
            b'&' => return self.scan_alias_or_anchor(TokenKind::Anchor),
            b'!' => return self.scan_tag(),
            b'|' | b'>' if self.flow_level == 0 => return self.scan_block_scalar(),
            b'\'' => return self.scan_flow_scalar(false),
            b'"' => return self.scan_flow_scalar(true),
            _ => {}
        }
        if !b"-?:,[]{}#&*!|>'\"%@`".contains(&byte)
            || (matches!(byte, b'?' | b':' | b'-') && self.is_plain_safe_non_blank(next))
        {
            return self.scan_plain_scalar();
        }
        self.set_error(
            "Unrecognized character while tokenizing.",
            Some(self.current),
        );
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Collection {
    BlockMapping,
    FlowMapping,
    InlineMapping,
    BlockSequence,
    FlowSequence,
    IndentlessSequence,
}

#[derive(Debug, Clone)]
enum NodeData {
    Null,
    Scalar,
    BlockScalar(Vec<u8>),
    Mapping(Collection),
    Sequence(Collection),
    Alias(String),
}

#[derive(Debug, Clone)]
struct Node {
    data: NodeData,
    start: Option<usize>,
    end: usize,
    anchor: String,
}

#[derive(Debug)]
enum HNodeData {
    Empty,
    Scalar(String),
    Sequence(Vec<usize>),
    Map(Vec<MapEntry>),
}

#[derive(Debug)]
struct MapEntry {
    key: String,
    value: Option<usize>,
    location: Location,
    is_valid: bool,
}

type Location = (Option<usize>, usize);

#[derive(Debug)]
struct HNode {
    data: HNodeData,
    location: Location,
    is_shared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    None,
    Single,
    Double,
}

pub trait Io {
    fn outputting(&self) -> bool;
    fn context_language(&self) -> LanguageKind;
    fn begin_mapping(&mut self);
    fn end_mapping(&mut self);
    fn preflight_key(&mut self, key: &str) -> Option<usize>;
    fn postflight_key(&mut self, save: usize);
    fn begin_sequence(&mut self) -> usize;
    fn end_sequence(&mut self);
    fn preflight_element(&mut self, index: usize) -> Option<usize>;
    fn postflight_element(&mut self, save: usize);
    fn can_elide_empty_sequence(&self) -> bool;
    fn begin_enum(&mut self);
    fn match_enum(&mut self, text: &str, is_current: bool) -> bool;
    fn match_enum_fallback(&mut self) -> bool;
    fn end_enum(&mut self);
    fn read_scalar(&mut self) -> String;
    fn write_scalar(&mut self, text: &str, quoting: Quoting);
    fn set_error(&mut self, message: &str);
}

pub trait Yaml {
    fn yamlize(&mut self, io: &mut dyn Io);

    fn is_empty_sequence(&self) -> bool {
        false
    }
}

impl dyn Io + '_ {
    pub fn map<T: Yaml>(&mut self, key: &str, value: &mut T) {
        if value.is_empty_sequence() && self.can_elide_empty_sequence() {
            return;
        }
        if let Some(save) = self.preflight_key(key) {
            value.yamlize(self);
            self.postflight_key(save);
        }
    }
}

pub fn yamlize_enum<T: Clone + PartialEq>(value: &mut T, io: &mut dyn Io, cases: &[(&str, T)]) {
    io.begin_enum();
    match_cases(value, io, cases);
    io.end_enum();
}

pub fn yamlize_enum_input<T: Clone + PartialEq>(
    value: &mut T,
    io: &mut dyn Io,
    cases: &[(&str, T)],
) -> bool {
    if io.outputting() {
        return false;
    }
    io.begin_enum();
    match_cases(value, io, cases);
    let matched = !io.match_enum_fallback();
    io.end_enum();
    matched
}

fn match_cases<T: Clone + PartialEq>(value: &mut T, io: &mut dyn Io, cases: &[(&str, T)]) {
    let outputting = io.outputting();
    for (text, case) in cases {
        if io.match_enum(text, outputting && value == case) {
            value.clone_from(case);
        }
    }
}

fn yamlize_scalar<T>(
    value: &mut T,
    io: &mut dyn Io,
    print: impl Fn(&T) -> (String, Quoting),
    parse: impl Fn(&str) -> Result<T, &'static str>,
) {
    if io.outputting() {
        let (text, quoting) = print(value);
        io.write_scalar(&text, quoting);
    } else {
        let text = io.read_scalar();
        match parse(&text) {
            Ok(parsed) => *value = parsed,
            Err(message) => io.set_error(message),
        }
    }
}

fn parse_bool(text: &str) -> Option<bool> {
    match text {
        "y" | "Y" | "on" | "On" | "ON" | "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" => {
            Some(true)
        }
        "n" | "N" | "no" | "No" | "NO" | "off" | "Off" | "OFF" | "false" | "False" | "FALSE" => {
            Some(false)
        }
        _ => None,
    }
}

fn parse_unsigned(text: &str) -> Option<u64> {
    let (digits, radix) = match text.split_at_checked(2) {
        Some(("0x" | "0X", rest)) => (rest, 16),
        Some(("0b" | "0B", rest)) => (rest, 2),
        Some(("0o", rest)) => (rest, 8),
        _ => match text.strip_prefix('0') {
            Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => (rest, 8),
            _ => (text, 10),
        },
    };
    if digits.is_empty() {
        return None;
    }
    let mut result = 0_u64;
    for c in digits.chars() {
        let next = result
            .wrapping_mul(u64::from(radix))
            .wrapping_add(u64::from(c.to_digit(radix)?));
        if next / u64::from(radix) < result {
            return None;
        }
        result = next;
    }
    Some(result)
}

fn parse_signed(text: &str) -> Option<i64> {
    if let Some(rest) = text.strip_prefix('-') {
        let magnitude = parse_unsigned(rest)?;
        (magnitude <= 1 << 63).then(|| magnitude.wrapping_neg().cast_signed())
    } else {
        i64::try_from(parse_unsigned(text)?).ok()
    }
}

impl Yaml for bool {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| (value.to_string(), Quoting::None),
            |text| parse_bool(text).ok_or("invalid boolean"),
        );
    }
}

impl Yaml for i8 {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| (value.to_string(), Quoting::None),
            |text| {
                let number = parse_signed(text).ok_or("invalid number")?;
                Self::try_from(number).map_err(|_| "out of range number")
            },
        );
    }
}

impl Yaml for i32 {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| (value.to_string(), Quoting::None),
            |text| {
                let number = parse_signed(text).ok_or("invalid number")?;
                Self::try_from(number).map_err(|_| "out of range number")
            },
        );
    }
}

impl Yaml for u32 {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| (value.to_string(), Quoting::None),
            |text| {
                let number = parse_unsigned(text).ok_or("invalid number")?;
                Self::try_from(number).map_err(|_| "out of range number")
            },
        );
    }
}

impl Yaml for String {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| (value.clone(), needs_quotes(value, true)),
            |text| Ok(text.to_owned()),
        );
    }
}

fn punctuator_kind(text: &str) -> Option<Kind> {
    PUNCTUATORS
        .into_iter()
        .find(|kind| kind.punctuator() == Some(text))
}

impl Yaml for Kind {
    fn yamlize(&mut self, io: &mut dyn Io) {
        yamlize_scalar(
            self,
            io,
            |value| {
                let text = value.punctuator().unwrap_or("unknown");
                (text.to_owned(), Quoting::None)
            },
            |text| punctuator_kind(text).ok_or("unknown operator"),
        );
    }
}

impl<T: Yaml + Default> Yaml for Vec<T> {
    fn yamlize(&mut self, io: &mut dyn Io) {
        let incoming = io.begin_sequence();
        let count = if io.outputting() {
            self.len()
        } else {
            incoming
        };
        for index in 0..count {
            if let Some(save) = io.preflight_element(index) {
                if index >= self.len() {
                    self.push(T::default());
                }
                if let Some(element) = self.get_mut(index) {
                    element.yamlize(io);
                }
                io.postflight_element(save);
            }
        }
        io.end_sequence();
    }

    fn is_empty_sequence(&self) -> bool {
        self.is_empty()
    }
}

impl Yaml for Words {
    fn yamlize(&mut self, io: &mut dyn Io) {
        self.to_mut().yamlize(io);
    }

    fn is_empty_sequence(&self) -> bool {
        self.is_empty()
    }
}

pub struct Input<'a> {
    scanner: Scanner<'a>,
    nodes: Vec<HNode>,
    aliases: FxHashMap<String, usize>,
    current: Option<usize>,
    language: LanguageKind,
    allow_unknown_keys: bool,
    scalar_match_found: bool,
    document_open: bool,
    has_collection_root: bool,
    root: Option<Node>,
    root_parsed: bool,
}

impl<'a> Input<'a> {
    #[must_use]
    pub fn new(
        buffer: &'a [u8],
        name: &'a str,
        language: LanguageKind,
        allow_unknown_keys: bool,
    ) -> Self {
        let mut input = Self {
            scanner: Scanner::new(buffer, name),
            nodes: Vec::new(),
            aliases: FxHashMap::default(),
            current: None,
            language,
            allow_unknown_keys,
            scalar_match_found: false,
            document_open: true,
            has_collection_root: false,
            root: None,
            root_parsed: false,
        };
        input.scanner.next();
        input.start_document();
        input
    }

    #[must_use]
    pub const fn error(&self) -> bool {
        self.scanner.error
    }

    #[must_use]
    pub fn into_diagnostics(self) -> String {
        self.scanner.diagnostics
    }

    fn start_document(&mut self) {
        self.root = None;
        self.root_parsed = false;
        self.has_collection_root = false;
        let mut is_directive = false;
        while matches!(
            self.scanner.peek_kind(),
            TokenKind::TagDirective | TokenKind::VersionDirective
        ) {
            self.scanner.next();
            is_directive = true;
        }
        if is_directive {
            let token = self.scanner.next();
            if token.kind != TokenKind::DocumentStart {
                self.scanner.set_error("Unexpected token", token.start);
            }
        }
        if self.scanner.peek_kind() == TokenKind::DocumentStart {
            self.scanner.next();
        }
    }

    fn parse_root(&mut self) {
        if !self.root_parsed {
            self.root = self.parse_block_node();
            self.root_parsed = self.root.is_some();
            self.has_collection_root = matches!(
                self.root.as_ref().map(|root| &root.data),
                Some(NodeData::Mapping(_) | NodeData::Sequence(_))
            );
        }
    }

    pub fn next_document(&mut self) {
        let before = self.scanner.consumed;
        let mut more = false;
        loop {
            if self.scanner.failed {
                break;
            }
            self.parse_root();
            if self.root.is_none() {
                break;
            }
            match self.scanner.peek_kind() {
                TokenKind::StreamEnd => break,
                TokenKind::DocumentEnd => {
                    self.scanner.next();
                }
                _ => {
                    more = true;
                    break;
                }
            }
        }
        self.document_open = more;
        if more {
            self.start_document();
            if before == self.scanner.consumed && !self.has_progress() {
                self.scanner.error = true;
                self.document_open = false;
            }
        }
    }

    fn has_progress(&mut self) -> bool {
        !matches!(
            self.scanner.peek_kind(),
            TokenKind::Value | TokenKind::BlockEnd | TokenKind::Error
        )
    }

    pub fn set_current_document(&mut self) -> bool {
        while self.document_open {
            self.parse_root();
            let Some(root) = self.root.clone() else {
                self.scanner.error = true;
                return false;
            };
            if matches!(root.data, NodeData::Null) {
                self.next_document();
                continue;
            }
            self.current = self.create_hnode(&root, 0);
            return true;
        }
        false
    }

    fn node(&mut self, data: NodeData, anchor: &Token) -> Node {
        let start = self.scanner.peek_start();
        Node {
            data,
            start,
            end: start.unwrap_or(0),
            anchor: self.text_after_indicator(anchor),
        }
    }

    fn text_after_indicator(&self, token: &Token) -> String {
        let text = token
            .start
            .and_then(|start| self.scanner.buffer.get(start + 1..token.end))
            .unwrap_or_default();
        String::from_utf8_lossy(text).into_owned()
    }

    fn null_node(&mut self) -> Node {
        self.node(NodeData::Null, &Token::default())
    }

    fn parse_block_node(&mut self) -> Option<Node> {
        let mut anchor = Token::default();
        let mut has_tag = false;
        let kind = loop {
            match self.scanner.peek_kind() {
                TokenKind::Alias => {
                    let token = self.scanner.next();
                    let name = self.text_after_indicator(&token);
                    return Some(self.node(NodeData::Alias(name), &Token::default()));
                }
                TokenKind::Anchor => {
                    if anchor.kind == TokenKind::Anchor {
                        let start = self.scanner.peek_start();
                        self.scanner
                            .set_error("Already encountered an anchor for this node!", start);
                        return None;
                    }
                    anchor = self.scanner.next();
                }
                TokenKind::Tag => {
                    if has_tag {
                        let start = self.scanner.peek_start();
                        self.scanner
                            .set_error("Already encountered a tag for this node!", start);
                        return None;
                    }
                    self.scanner.next();
                    has_tag = true;
                }
                other => break other,
            }
        };
        let data = match kind {
            TokenKind::BlockEntry => NodeData::Sequence(Collection::IndentlessSequence),
            TokenKind::Key => NodeData::Mapping(Collection::InlineMapping),
            TokenKind::BlockSequenceStart => {
                self.scanner.next();
                NodeData::Sequence(Collection::BlockSequence)
            }
            TokenKind::BlockMappingStart => {
                self.scanner.next();
                NodeData::Mapping(Collection::BlockMapping)
            }
            TokenKind::FlowSequenceStart => {
                self.scanner.next();
                NodeData::Sequence(Collection::FlowSequence)
            }
            TokenKind::FlowMappingStart => {
                self.scanner.next();
                NodeData::Mapping(Collection::FlowMapping)
            }
            TokenKind::Scalar | TokenKind::BlockScalar => {
                let token = self.scanner.next();
                let data = if kind == TokenKind::Scalar {
                    NodeData::Scalar
                } else {
                    NodeData::BlockScalar(token.value)
                };
                let mut node = self.node(data, &anchor);
                node.start = token.start;
                node.end = token.end;
                return Some(node);
            }
            TokenKind::FlowMappingEnd | TokenKind::FlowSequenceEnd | TokenKind::FlowEntry => {
                if self.has_collection_root {
                    return Some(self.null_node());
                }
                let start = self.scanner.peek_start();
                self.scanner.set_error("Unexpected token", start);
                return None;
            }
            TokenKind::Error => return None,
            _ => return Some(self.null_node()),
        };
        Some(self.node(data, &anchor))
    }

    fn key_node(&mut self) -> Option<Node> {
        match self.scanner.peek_kind() {
            TokenKind::BlockEnd | TokenKind::Value | TokenKind::Error => {
                return Some(self.null_node());
            }
            TokenKind::Key => {
                self.scanner.next();
            }
            _ => {}
        }
        if matches!(
            self.scanner.peek_kind(),
            TokenKind::BlockEnd | TokenKind::Value
        ) {
            return Some(self.null_node());
        }
        self.parse_block_node()
    }

    fn value_node(&mut self, key: Option<&Node>, depth: u32) -> Option<Node> {
        let Some(key) = key else {
            let start = self.scanner.peek_start();
            self.scanner.set_error("Null key in Key Value.", start);
            return Some(self.null_node());
        };
        self.skip_node(key, depth);
        if self.scanner.failed {
            return Some(self.null_node());
        }
        match self.scanner.peek_kind() {
            TokenKind::BlockEnd
            | TokenKind::FlowMappingEnd
            | TokenKind::Key
            | TokenKind::FlowEntry
            | TokenKind::Error => return Some(self.null_node()),
            TokenKind::Value => {
                self.scanner.next();
            }
            _ => {
                let start = self.scanner.peek_start();
                self.scanner
                    .set_error("Unexpected token in Key Value.", start);
                return Some(self.null_node());
            }
        }
        if matches!(
            self.scanner.peek_kind(),
            TokenKind::BlockEnd | TokenKind::Key
        ) {
            return Some(self.null_node());
        }
        self.parse_block_node()
    }

    fn skip_node(&mut self, node: &Node, depth: u32) {
        if depth > MAX_DEPTH {
            self.scanner.set_error("nesting too deep", node.start);
            return;
        }
        match node.data {
            NodeData::Mapping(kind) => {
                let mut is_first = true;
                while self.next_map_entry(kind, is_first) {
                    is_first = false;
                    let key = self.key_node();
                    if key.is_some() {
                        let value = self.value_node(key.as_ref(), depth + 1);
                        if let Some(value) = value {
                            self.skip_node(&value, depth + 1);
                        }
                    }
                }
            }
            NodeData::Sequence(kind) => {
                let mut after_flow_entry = true;
                while let Some(entry) = self.next_sequence_entry(kind, &mut after_flow_entry) {
                    self.skip_node(&entry, depth + 1);
                }
            }
            _ => {}
        }
    }

    fn next_map_entry(&mut self, kind: Collection, is_first: bool) -> bool {
        loop {
            if self.scanner.failed || (!is_first && kind == Collection::InlineMapping) {
                return false;
            }
            let start = self.scanner.peek_start();
            match (self.scanner.peek_kind(), kind) {
                (TokenKind::Key | TokenKind::Scalar, _) => return true,
                (TokenKind::BlockEnd, Collection::BlockMapping)
                | (
                    TokenKind::FlowMappingEnd,
                    Collection::FlowMapping | Collection::InlineMapping,
                ) => {
                    self.scanner.next();
                    return false;
                }
                (TokenKind::Error, _) => return false,
                (_, Collection::BlockMapping) => {
                    self.scanner
                        .set_error("Unexpected token. Expected Key or Block End", start);
                    return false;
                }
                (TokenKind::FlowEntry, _) => {
                    self.scanner.next();
                }
                _ => {
                    self.scanner.set_error(
                        "Unexpected token. Expected Key, Flow Entry, or Flow Mapping End.",
                        start,
                    );
                    return false;
                }
            }
        }
    }

    fn next_sequence_entry(
        &mut self,
        kind: Collection,
        after_flow_entry: &mut bool,
    ) -> Option<Node> {
        loop {
            if self.scanner.failed {
                return None;
            }
            let start = self.scanner.peek_start();
            let token = self.scanner.peek_kind();
            if kind != Collection::FlowSequence {
                match token {
                    TokenKind::BlockEntry => {
                        self.scanner.next();
                        return self.parse_block_node();
                    }
                    _ if kind == Collection::IndentlessSequence => {}
                    TokenKind::BlockEnd => {
                        self.scanner.next();
                    }
                    TokenKind::Error => {}
                    _ => self.scanner.set_error(
                        "Unexpected token. Expected Block Entry or Block End.",
                        start,
                    ),
                }
                return None;
            }
            match token {
                TokenKind::FlowEntry => {
                    self.scanner.next();
                    *after_flow_entry = true;
                }
                TokenKind::FlowSequenceEnd => {
                    self.scanner.next();
                    return None;
                }
                TokenKind::Error => return None,
                TokenKind::StreamEnd | TokenKind::DocumentEnd | TokenKind::DocumentStart => {
                    self.scanner.set_error("Could not find closing ]!", start);
                    return None;
                }
                _ => {
                    if !*after_flow_entry {
                        self.scanner.set_error("Expected , between entries!", start);
                        return None;
                    }
                    let entry = self.parse_block_node();
                    *after_flow_entry = false;
                    return entry;
                }
            }
        }
    }

    fn add_hnode(&mut self, node: &Node, data: HNodeData) -> usize {
        let id = self.nodes.len();
        self.nodes.push(HNode {
            data,
            location: (node.start, node.end),
            is_shared: !node.anchor.is_empty(),
        });
        if !node.anchor.is_empty() {
            self.aliases.insert(node.anchor.clone(), id);
        }
        id
    }

    fn create_hnode(&mut self, node: &Node, depth: u32) -> Option<usize> {
        if depth > MAX_DEPTH {
            self.scanner.set_error("nesting too deep", node.start);
            return None;
        }
        let data = match &node.data {
            NodeData::Null => HNodeData::Empty,
            NodeData::Scalar => HNodeData::Scalar(self.scalar_value(node)),
            NodeData::BlockScalar(value) => {
                HNodeData::Scalar(String::from_utf8_lossy(value).into_owned())
            }
            NodeData::Alias(name) => {
                let found = self.aliases.get(name).copied();
                if found.is_none() {
                    self.report((node.start, node.end), &format!("undefined alias '{name}'"));
                }
                return found;
            }
            NodeData::Sequence(kind) => {
                let mut entries = Vec::new();
                let mut after_flow_entry = true;
                while let Some(entry) = self.next_sequence_entry(*kind, &mut after_flow_entry) {
                    let id = self.create_hnode(&entry, depth + 1);
                    if self.scanner.error {
                        break;
                    }
                    entries.extend(id);
                }
                HNodeData::Sequence(entries)
            }
            NodeData::Mapping(kind) => HNodeData::Map(self.map_entries(*kind, depth)),
        };
        Some(self.add_hnode(node, data))
    }

    fn map_entries(&mut self, kind: Collection, depth: u32) -> Vec<MapEntry> {
        let mut entries: Vec<MapEntry> = Vec::new();
        let mut is_first = true;
        while self.next_map_entry(kind, is_first) {
            is_first = false;
            let key_node = self.key_node();
            let value = self.value_node(key_node.as_ref(), depth + 1);
            let location = key_node
                .as_ref()
                .map_or((None, 0), |key| (key.start, key.end));
            let key = key_node.filter(|key| matches!(key.data, NodeData::Scalar));
            let (Some(key_node), Some(value)) = (&key, &value) else {
                if key.is_none() {
                    self.report(location, "Map key must be a scalar");
                }
                if value.is_none() {
                    self.report(location, "Map value must not be empty");
                }
                break;
            };
            let key = self.scalar_value(key_node);
            if entries.iter().any(|entry| entry.key == key) {
                self.report(location, &format!("duplicated mapping key '{key}'"));
            }
            let value = self.create_hnode(value, depth + 1);
            if self.scanner.error {
                break;
            }
            entries.push(MapEntry {
                key,
                value,
                location,
                is_valid: false,
            });
        }
        entries
    }

    fn scalar_value(&mut self, node: &Node) -> String {
        let buffer = self.scanner.buffer;
        let start = node.start.unwrap_or(0);
        let raw = buffer.get(start..node.end).unwrap_or_default();
        let quote = raw.first().copied().unwrap_or(0);
        let bytes = if matches!(quote, b'"' | b'\'') && raw.len() >= 2 {
            self.unfold(start + 1, node.end - 1, quote)
        } else {
            let len = raw
                .iter()
                .rposition(|byte| !matches!(byte, b'\r' | b'\n' | b' ' | b'\t'))
                .map_or(0, |position| position + 1);
            self.unfold(start, start + len, 0)
        };
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn unfold(&mut self, mut start: usize, end: usize, quote: u8) -> Vec<u8> {
        let buffer = self.scanner.buffer;
        let part = |from: usize, to: usize| buffer.get(from..to).unwrap_or_default();
        let is_special = |byte: u8| {
            matches!(byte, b'\r' | b'\n')
                || (quote == b'"' && byte == b'\\')
                || (quote == b'\'' && byte == b'\'')
        };
        let skip_white = |position: usize| {
            let rest = part(position, end).iter();
            position + rest.take_while(|byte| matches!(byte, b' ' | b'\t')).count()
        };
        let mut out: Vec<u8> = Vec::with_capacity(end - start);
        let mut last_new_line = 0_u8;
        while let Some((index, &byte)) = part(start, end)
            .iter()
            .enumerate()
            .find(|(_, byte)| is_special(**byte))
        {
            let position = start + index;
            if !matches!(byte, b'\r' | b'\n') {
                out.extend_from_slice(part(start, position));
                last_new_line = 0;
                if quote == b'\'' {
                    out.push(b'\'');
                    start = (position + 2).min(end);
                    continue;
                }
                let Some(next) = self.unescape(position + 1, end, &mut out) else {
                    out.clear();
                    return out;
                };
                start = if matches!(buffer.get(position + 1), Some(b'\r' | b'\n')) {
                    skip_white(next)
                } else {
                    next
                };
                continue;
            }
            if let Some(last) = part(start, position)
                .iter()
                .rposition(|byte| !matches!(byte, b' ' | b'\t'))
            {
                out.extend_from_slice(part(start, start + last + 1));
                out.push(b' ');
                last_new_line = b' ';
            } else {
                match last_new_line {
                    b' ' => {
                        out.pop();
                        out.push(b'\n');
                        last_new_line = b'\n';
                    }
                    b'\n' => out.push(b'\n'),
                    _ => {
                        out.push(b' ');
                        last_new_line = b' ';
                    }
                }
            }
            let is_crlf = part(position, end).starts_with(b"\r\n");
            start = skip_white(position + 1 + usize::from(is_crlf));
        }
        out.extend_from_slice(part(start, end));
        out
    }

    fn unescape(&mut self, position: usize, end: usize, out: &mut Vec<u8>) -> Option<usize> {
        let rest = self.scanner.buffer.get(position..end).unwrap_or_default();
        let Some((&byte, after)) = rest.split_first() else {
            self.scanner
                .set_error("Unrecognized escape code", position.checked_sub(1));
            return None;
        };
        let simple = match byte {
            b'\r' if after.starts_with(b"\n") => {
                return Some(position + 2);
            }
            b'\r' | b'\n' => return Some(position + 1),
            b'0' => 0x00,
            b'a' => 0x07,
            b'b' => 0x08,
            b't' | b'\t' => 0x09,
            b'n' => 0x0A,
            b'v' => 0x0B,
            b'f' => 0x0C,
            b'r' => 0x0D,
            b'e' => 0x1B,
            b' ' => 0x20,
            b'"' => 0x22,
            b'/' => 0x2F,
            b'\\' => 0x5C,
            b'N' => 0x85,
            b'_' => 0xA0,
            b'L' => 0x2028,
            b'P' => 0x2029,
            b'x' | b'u' | b'U' => {
                let digits = match byte {
                    b'x' => 2,
                    b'u' => 4,
                    _ => 8,
                };
                let first = position + 1;
                let Some(code) = after.get(..digits) else {
                    return Some(first);
                };
                let value = std::str::from_utf8(code)
                    .ok()
                    .filter(|text| text.bytes().all(|byte| byte.is_ascii_hexdigit()))
                    .and_then(|text| u32::from_str_radix(text, 16).ok())
                    .unwrap_or(0xFFFD);
                push_code_point(value, out);
                return Some(first + digits);
            }
            _ => {
                self.scanner
                    .set_error("Unrecognized escape code", Some(position));
                return None;
            }
        };
        push_code_point(simple, out);
        Some(position + 1)
    }

    fn report(&mut self, location: Location, message: &str) {
        let range = location.0.map(|start| (start, location.1));
        self.scanner.print(location.0, message, range);
        self.scanner.error = true;
    }

    fn report_at_current(&mut self, message: &str) {
        let location = self
            .current
            .and_then(|id| self.nodes.get(id))
            .map_or((None, 0), |node| node.location);
        self.report(location, message);
    }

    fn current_data(&self) -> Option<&HNodeData> {
        self.current
            .and_then(|id| self.nodes.get(id))
            .map(|node| &node.data)
    }

    fn add_missing_key(&mut self, key: &str) {
        if let Some(entries) = self.current_map() {
            entries.push(MapEntry {
                key: key.to_owned(),
                value: None,
                location: (None, 0),
                is_valid: true,
            });
        }
    }

    fn current_map(&mut self) -> Option<&mut Vec<MapEntry>> {
        match self.nodes.get_mut(self.current?) {
            Some(HNode {
                data: HNodeData::Map(entries),
                ..
            }) => Some(entries),
            _ => None,
        }
    }
}

impl Io for Input<'_> {
    fn outputting(&self) -> bool {
        false
    }

    fn context_language(&self) -> LanguageKind {
        self.language
    }

    fn begin_mapping(&mut self) {
        if self.scanner.error {
            return;
        }
        if let Some(entries) = self.current_map() {
            for entry in entries {
                entry.is_valid = false;
            }
        }
    }

    fn end_mapping(&mut self) {
        if self.scanner.error || self.allow_unknown_keys {
            return;
        }
        let unknown = self
            .current_map()
            .and_then(|entries| entries.iter().find(|entry| !entry.is_valid))
            .map(|entry| (entry.location, format!("unknown key '{}'", entry.key)));
        if let Some((location, message)) = unknown {
            self.report(location, &message);
        }
    }

    fn preflight_key(&mut self, key: &str) -> Option<usize> {
        if self.scanner.error {
            return None;
        }
        let current = self.current?;
        let Some(entries) = self.current_map() else {
            if !matches!(self.current_data(), Some(HNodeData::Empty)) {
                self.report_at_current("not a mapping");
            }
            return None;
        };
        let value = if let Some(entry) = entries.iter_mut().find(|entry| entry.key == key) {
            entry.is_valid = true;
            entry.value?
        } else {
            if self.nodes.get(current).is_some_and(|node| node.is_shared) {
                self.add_missing_key(key);
            }
            return None;
        };
        self.current = Some(value);
        Some(current)
    }

    fn postflight_key(&mut self, save: usize) {
        self.current = Some(save);
    }

    fn begin_sequence(&mut self) -> usize {
        match self.current_data() {
            Some(HNodeData::Sequence(entries)) => entries.len(),
            Some(HNodeData::Empty) => 0,
            Some(HNodeData::Scalar(value))
                if matches!(value.as_str(), "null" | "Null" | "NULL" | "~") =>
            {
                0
            }
            _ => {
                self.report_at_current("not a sequence");
                0
            }
        }
    }

    fn end_sequence(&mut self) {}

    fn preflight_element(&mut self, index: usize) -> Option<usize> {
        if self.scanner.error {
            return None;
        }
        let Some(HNodeData::Sequence(entries)) = self.current_data() else {
            return None;
        };
        let entry = *entries.get(index)?;
        self.current.replace(entry)
    }

    fn postflight_element(&mut self, save: usize) {
        self.current = Some(save);
    }

    fn can_elide_empty_sequence(&self) -> bool {
        false
    }

    fn begin_enum(&mut self) {
        self.scalar_match_found = false;
    }

    fn match_enum(&mut self, text: &str, _is_current: bool) -> bool {
        if self.scalar_match_found {
            return false;
        }
        if let Some(HNodeData::Scalar(value)) = self.current_data()
            && value == text
        {
            self.scalar_match_found = true;
            return true;
        }
        false
    }

    fn match_enum_fallback(&mut self) -> bool {
        !std::mem::replace(&mut self.scalar_match_found, true)
    }

    fn end_enum(&mut self) {
        if !self.scalar_match_found {
            self.report_at_current("unknown enumerated scalar");
        }
    }

    fn read_scalar(&mut self) -> String {
        if let Some(HNodeData::Scalar(value)) = self.current_data() {
            return value.clone();
        }
        self.report_at_current("unexpected scalar");
        String::new()
    }

    fn write_scalar(&mut self, _text: &str, _quoting: Quoting) {}

    fn set_error(&mut self, message: &str) {
        self.report_at_current(message);
    }
}

fn is_numeric<'t>(text: &'t str) -> bool {
    let after_digits = |text: &'t str| text.trim_start_matches(|c: char| c.is_ascii_digit());
    if matches!(text, "" | "+" | "-") {
        return false;
    }
    if matches!(text, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let tail = text.strip_prefix(['-', '+']).unwrap_or(text);
    if matches!(tail, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    if let Some(rest) = text.strip_prefix("0o") {
        return !rest.is_empty() && rest.bytes().all(|byte| (b'0'..=b'7').contains(&byte));
    }
    if let Some(rest) = text.strip_prefix("0x") {
        return !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    if let Some(rest) = tail.strip_prefix('.')
        && !rest.starts_with(|c: char| c.is_ascii_digit())
    {
        return false;
    }
    if tail.starts_with(['E', 'e']) {
        return false;
    }
    let mut rest = after_digits(tail);
    if rest.is_empty() {
        return true;
    }
    if let Some(fraction) = rest.strip_prefix('.') {
        rest = after_digits(fraction);
        if rest.is_empty() {
            return true;
        }
    }
    let Some(exponent) = rest.strip_prefix(['e', 'E']) else {
        return false;
    };
    let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    !digits.is_empty() && after_digits(digits).is_empty()
}

fn needs_quotes(text: &str, preserve_as_string: bool) -> Quoting {
    let bytes = text.as_bytes();
    let (Some(first), Some(last)) = (bytes.first(), bytes.last()) else {
        return Quoting::Single;
    };
    let is_space = |byte: &u8| matches!(byte, b' ' | 0x09..=0x0D);
    let mut needed = Quoting::None;
    if is_space(first)
        || is_space(last)
        || b"-?:\\,[]{}#&*!|>'\"%@`".contains(first)
        || (preserve_as_string
            && (matches!(
                text,
                "null"
                    | "Null"
                    | "NULL"
                    | "~"
                    | "true"
                    | "True"
                    | "TRUE"
                    | "false"
                    | "False"
                    | "FALSE"
            ) || is_numeric(text)))
    {
        needed = Quoting::Single;
    }
    for &byte in bytes {
        match byte {
            b'0'..=b'9'
            | b'a'..=b'z'
            | b'A'..=b'Z'
            | b'_'
            | b'-'
            | b'^'
            | b'.'
            | b','
            | b' '
            | b'\t' => {}
            0..=0x1F | 0x7F..=0xFF => return Quoting::Double,
            _ => needed = Quoting::Single,
        }
    }
    needed
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\0"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\x0B' => out.push_str("\\v"),
            '\x0C' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\x1B' => out.push_str("\\e"),
            '\u{85}' => out.push_str("\\N"),
            '\u{A0}' => out.push_str("\\_"),
            '\u{2028}' => out.push_str("\\L"),
            '\u{2029}' => out.push_str("\\P"),
            '\x7F' => out.push(c),
            c if c.is_control() => {
                let _ = write!(out, "\\x{:02X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    SequenceFirst,
    SequenceOther,
    MapFirst,
    MapOther,
}

impl State {
    const fn is_sequence(self) -> bool {
        matches!(self, Self::SequenceFirst | Self::SequenceOther)
    }
}

const NEW_LINE: &str = "\n";
const KEY_PADDING: &str = "                ";

pub struct Output {
    out: String,
    states: Vec<State>,
    padding: &'static str,
    padding_before_container: &'static str,
    enum_match_found: bool,
}

impl Default for Output {
    fn default() -> Self {
        Self::new()
    }
}

impl Output {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            out: String::new(),
            states: Vec::new(),
            padding: "",
            padding_before_container: "",
            enum_match_found: false,
        }
    }

    pub fn begin_documents(&mut self) {
        self.up_to_end_of_line("---");
    }

    #[must_use]
    pub fn finish(mut self) -> String {
        self.out.push_str("\n...\n");
        self.out
    }

    fn quoted(&mut self, text: &str, quoting: Quoting) {
        match quoting {
            Quoting::None => self.out.push_str(text),
            Quoting::Single => {
                self.out.push('\'');
                self.out.push_str(&text.replace('\'', "''"));
                self.out.push('\'');
            }
            Quoting::Double => {
                self.out.push('"');
                self.out.push_str(&escape(text));
                self.out.push('"');
            }
        }
    }

    fn up_to_end_of_line(&mut self, text: &str) {
        self.out.push_str(text);
        self.padding = NEW_LINE;
    }

    fn new_line_check(&mut self, is_empty_sequence: bool) {
        let padding = std::mem::take(&mut self.padding);
        self.out.push_str(padding);
        let Some(&last) = self.states.last() else {
            return;
        };
        if padding != NEW_LINE || is_empty_sequence {
            return;
        }
        let mut indent = self.states.len() - 1;
        let mut states = self.states.iter().rev().copied().peekable();
        let mut nested = false;
        if last.is_sequence() {
            nested = true;
            indent += 1;
        } else if last == State::MapFirst {
            nested = true;
            states.next();
        }
        let mut dashes = 0;
        if nested {
            for state in states {
                if !state.is_sequence() {
                    break;
                }
                dashes += 1;
                if state != State::SequenceFirst {
                    break;
                }
            }
        }
        for _ in dashes..indent {
            self.out.push_str("  ");
        }
        for _ in 0..dashes {
            self.out.push_str("- ");
        }
    }

    fn replace_state(&mut self, from: State, to: State) {
        if let Some(state) = self.states.last_mut()
            && *state == from
        {
            *state = to;
        }
    }

    fn end_container(&mut self, first: State, text: &str) {
        if self.states.last() == Some(&first) {
            self.padding = self.padding_before_container;
            self.new_line_check(first == State::SequenceFirst);
            self.out.push_str(text);
            self.padding = NEW_LINE;
        }
        self.states.pop();
    }

    fn begin_container(&mut self, state: State) {
        self.states.push(state);
        self.padding_before_container = self.padding;
        self.padding = NEW_LINE;
    }
}

impl Io for Output {
    fn outputting(&self) -> bool {
        true
    }

    fn context_language(&self) -> LanguageKind {
        LanguageKind::None
    }

    fn begin_mapping(&mut self) {
        self.begin_container(State::MapFirst);
    }

    fn end_mapping(&mut self) {
        self.end_container(State::MapFirst, "{}");
    }

    fn preflight_key(&mut self, key: &str) -> Option<usize> {
        self.new_line_check(false);
        self.quoted(key, needs_quotes(key, false));
        self.out.push(':');
        self.padding = KEY_PADDING
            .get(key.len()..)
            .filter(|padding| !padding.is_empty())
            .unwrap_or(" ");
        Some(0)
    }

    fn postflight_key(&mut self, _save: usize) {
        self.replace_state(State::MapFirst, State::MapOther);
    }

    fn begin_sequence(&mut self) -> usize {
        self.begin_container(State::SequenceFirst);
        0
    }

    fn end_sequence(&mut self) {
        self.end_container(State::SequenceFirst, "[]");
    }

    fn preflight_element(&mut self, _index: usize) -> Option<usize> {
        Some(0)
    }

    fn postflight_element(&mut self, _save: usize) {
        self.replace_state(State::SequenceFirst, State::SequenceOther);
    }

    fn can_elide_empty_sequence(&self) -> bool {
        match self.states.as_slice() {
            [.., outer, State::MapFirst] => !outer.is_sequence(),
            _ => true,
        }
    }

    fn begin_enum(&mut self) {
        self.enum_match_found = false;
    }

    fn match_enum(&mut self, text: &str, is_current: bool) -> bool {
        if is_current && !self.enum_match_found {
            self.new_line_check(false);
            self.up_to_end_of_line(text);
            self.enum_match_found = true;
        }
        false
    }

    fn match_enum_fallback(&mut self) -> bool {
        !std::mem::replace(&mut self.enum_match_found, true)
    }

    fn end_enum(&mut self) {}

    fn read_scalar(&mut self) -> String {
        String::new()
    }

    fn write_scalar(&mut self, text: &str, quoting: Quoting) {
        self.new_line_check(false);
        if text.is_empty() {
            self.up_to_end_of_line("''");
        } else {
            self.quoted(text, quoting);
            self.up_to_end_of_line("");
        }
    }

    fn set_error(&mut self, _message: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_next_to_wide_characters() {
        for text in [
            "0x\u{e9}",
            "0\u{e9}",
            "\u{e9}0",
            "0b\u{4e2d}",
            "0o\u{e9}",
            "1\u{1f600}",
        ] {
            assert_eq!(parse_unsigned(text), None, "{text}");
            assert!(!is_numeric(text), "{text}");
        }
        for (text, value) in [
            ("0X1f", 31),
            ("0B11", 3),
            ("0o17", 15),
            ("017", 15),
            ("0", 0),
            ("90", 90),
        ] {
            assert_eq!(parse_unsigned(text), Some(value), "{text}");
        }
        for text in ["12.5e+3", "-1", ".5", "1.", "0x1F", "0o7"] {
            assert!(is_numeric(text), "{text}");
        }
        for text in [
            "12.\u{e9}",
            "1.5e\u{e9}",
            "+\u{e9}",
            ".\u{e9}",
            "1.5e",
            "0x\u{e9}",
        ] {
            assert!(!is_numeric(text), "{text}");
        }
    }

    #[test]
    fn messages_about_lines_with_wide_characters() {
        let buffer = "a\n\u{e9}\u{4e2d}x\r\nb: c\n".as_bytes();
        for position in 0..=buffer.len() + 2 {
            let text = format_message(buffer, "-", Some(position), "error", "m", Some((3, 5)));
            assert!(text.starts_with("<stdin>:"), "{text}");
        }
        assert_eq!(
            format_message(buffer, "f", Some(5), "error", "m", None),
            "f:2:4: error: m\n\u{e9}\u{4e2d}x\n"
        );
        assert_eq!(
            format_message(buffer, "f", Some(12), "error", "m", Some((10, 14))),
            "f:3:3: error: m\nb: c\n~~^~\n"
        );
        assert_eq!(
            format_message(b"a", "f", Some(9), "error", "m", None),
            "f:1:2: error: m\na\n ^\n"
        );
    }

    #[test]
    fn scalars_with_wide_characters() {
        for (text, value) in [
            ("\"\u{e9}\\x41\u{4e2d}\"", "\u{e9}A\u{4e2d}"),
            ("\"\\x4\u{e9}\"", "\u{fffd}\u{fffd}"),
            ("\"\\u\u{e9}\"", "\u{e9}"),
            ("\"\u{e9} \r\n  \u{4e2d}\"", "\u{e9} \u{4e2d}"),
            ("\"\u{e9}\\\r\n  \u{4e2d}\"", "\u{e9}\u{4e2d}"),
            ("\"\u{e9}\n\n\n\u{4e2d}\"", "\u{e9}\n\n\u{4e2d}"),
            ("'\u{e9}''\u{4e2d}'", "\u{e9}'\u{4e2d}"),
            ("\u{e9} \u{4e2d} ", "\u{e9} \u{4e2d}"),
        ] {
            let mut input = Input::new(text.as_bytes(), "f", LanguageKind::Cpp, false);
            let node = Node {
                data: NodeData::Scalar,
                start: Some(0),
                end: text.len(),
                anchor: String::new(),
            };
            assert_eq!(input.scalar_value(&node), value, "{text:?}");
        }
    }
}
