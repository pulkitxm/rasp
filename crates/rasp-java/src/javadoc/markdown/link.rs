/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use super::super::text::{is_space, run_end};
use crate::text::span;

#[derive(Clone, Copy)]
pub(super) struct Cursor<'t> {
    pub text: &'t [u8],
    pub at: usize,
}

impl Cursor<'_> {
    pub(super) fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    pub(super) const fn is_at_end(&self) -> bool {
        self.at >= self.text.len()
    }

    pub(super) fn next_is(&mut self, byte: u8) -> bool {
        let matches = self.peek() == Some(byte);
        self.at += usize::from(matches);
        matches
    }

    pub(super) fn next_are(&mut self, expected: &[u8]) -> bool {
        let rest = self.text.get(self.at..);
        let matches = rest.is_some_and(|rest| rest.starts_with(expected));
        if matches {
            self.at += expected.len();
        }
        matches
    }

    pub(super) fn skip(&mut self, accept: impl Fn(u8) -> bool) -> usize {
        let start = self.at;
        self.at = run_end(self.text, start, accept);
        self.at - start
    }

    pub(super) fn skip_space(&mut self) -> usize {
        self.skip(is_space)
    }

    pub(super) fn find(&mut self, accept: impl Fn(u8) -> bool) -> Option<usize> {
        let count = self.skip(|byte| !accept(byte));
        (!self.is_at_end()).then_some(count)
    }

    pub(super) fn find_byte(&mut self, needle: u8) -> Option<usize> {
        self.find(|byte| byte == needle)
    }

    fn skip_escaped(&mut self) {
        self.at += 1;
        if self.peek().is_some_and(|byte| byte.is_ascii_punctuation()) {
            self.at += 1;
        }
    }

    fn is_at_control(&self) -> bool {
        self.peek().is_some_and(|byte| match byte {
            0 => false,
            0xC2 => self
                .text
                .get(self.at + 1)
                .is_some_and(|byte| (0x80..0xA0).contains(byte)),
            byte => byte.is_ascii_control(),
        })
    }

    pub(super) fn skip_label_content(&mut self) -> bool {
        while let Some(byte) = self.peek() {
            match byte {
                b'\\' => self.skip_escaped(),
                b']' => return true,
                b'[' => return false,
                _ => self.at += 1,
            }
        }
        true
    }

    pub(super) fn skip_destination(&mut self) -> bool {
        if self.is_at_end() {
            return false;
        }
        if !self.next_is(b'<') {
            return self.skip_bare_destination();
        }
        while let Some(byte) = self.peek() {
            match byte {
                b'\\' => self.skip_escaped(),
                b'\n' | b'<' => return false,
                b'>' => {
                    self.at += 1;
                    return true;
                }
                _ => self.at += 1,
            }
        }
        false
    }

    fn skip_bare_destination(&mut self) -> bool {
        const MAX_NESTED_PARENTHESES: usize = 32;
        let start = self.at;
        let mut depth = 0;
        while let Some(byte) = self.peek() {
            match byte {
                b' ' => return self.at > start,
                b'\\' => {
                    self.skip_escaped();
                    continue;
                }
                b'(' if depth == MAX_NESTED_PARENTHESES => return false,
                b'(' => depth += 1,
                b')' if depth == 0 => return true,
                b')' => depth -= 1,
                _ if self.is_at_control() => return self.at > start,
                _ => {}
            }
            self.at += 1;
        }
        true
    }

    pub(super) fn skip_title_content(&mut self, end: u8) -> bool {
        while let Some(byte) = self.peek() {
            match byte {
                b'\\' => self.skip_escaped(),
                _ if byte == end => return true,
                b'(' if end == b')' => return false,
                _ => self.at += 1,
            }
        }
        true
    }

    fn skip_title(&mut self) {
        if let Some(end) = self.peek().and_then(title_end) {
            self.at += 1;
            if self.skip_title_content(end) && !self.is_at_end() {
                self.at += 1;
            }
        }
    }

    pub(super) fn skip_inline_destination(&mut self) -> bool {
        if !self.next_is(b'(') {
            return false;
        }
        _ = self.skip_space();
        if !self.skip_destination() {
            return false;
        }
        if self.skip_space() > 0 {
            self.skip_title();
            _ = self.skip_space();
        }
        self.next_is(b')')
    }
}

const fn title_end(start: u8) -> Option<u8> {
    match start {
        b'"' | b'\'' => Some(start),
        b'(' => Some(b')'),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Start,
    Label,
    Destination,
    StartTitle,
    Title(u8),
    Paragraph,
}

#[derive(Default)]
pub(super) struct DefinitionScanner {
    state: State,
    label_length: usize,
    label_has_content: bool,
}

enum Step {
    Continue,
    Fail,
    Found,
}

impl DefinitionScanner {
    pub(super) fn finds_definition(&mut self, line: &str) -> bool {
        const MAX_LABEL_LENGTH: usize = 999;
        if self.state == State::Paragraph {
            return false;
        }
        let mut cursor = Cursor {
            text: line.as_bytes(),
            at: 0,
        };
        while !cursor.is_at_end() {
            let step = match self.state {
                State::Start => self.start(&mut cursor),
                State::Label => self.label(&mut cursor, line, MAX_LABEL_LENGTH),
                State::Destination => self.destination(&mut cursor),
                State::StartTitle => self.start_title(&mut cursor),
                State::Title(end) => Self::title(&mut cursor, end),
                State::Paragraph => Step::Fail,
            };
            match step {
                Step::Continue => {}
                Step::Found => return true,
                Step::Fail => {
                    self.state = State::Paragraph;
                    return false;
                }
            }
        }
        false
    }

    fn start(&mut self, cursor: &mut Cursor<'_>) -> Step {
        _ = cursor.skip_space();
        if !cursor.next_is(b'[') {
            return Step::Fail;
        }
        self.state = State::Label;
        self.label_length = usize::from(cursor.is_at_end());
        self.label_has_content = false;
        Step::Continue
    }

    fn label(&mut self, cursor: &mut Cursor<'_>, line: &str, max_length: usize) -> Step {
        let start = cursor.at;
        if !cursor.skip_label_content() {
            return Step::Fail;
        }
        let label = span(line, start, cursor.at);
        self.label_length += super::super::text::utf16_len(label);
        self.label_has_content |= label.bytes().any(|byte| !matches!(byte, 1..=b' '));
        if cursor.is_at_end() {
            self.label_length += 1;
            return Step::Continue;
        }
        cursor.at += 1;
        if !cursor.next_is(b':') || self.label_length > max_length || !self.label_has_content {
            return Step::Fail;
        }
        self.state = State::Destination;
        _ = cursor.skip_space();
        Step::Continue
    }

    fn destination(&mut self, cursor: &mut Cursor<'_>) -> Step {
        _ = cursor.skip_space();
        if !cursor.skip_destination() {
            return Step::Fail;
        }
        let spaces = cursor.skip_space();
        if cursor.is_at_end() {
            return Step::Found;
        }
        if spaces == 0 {
            return Step::Fail;
        }
        self.state = State::StartTitle;
        Step::Continue
    }

    fn start_title(&mut self, cursor: &mut Cursor<'_>) -> Step {
        _ = cursor.skip_space();
        self.state = match cursor.peek().and_then(title_end) {
            Some(end) => {
                cursor.at += 1;
                State::Title(end)
            }
            None => State::Start,
        };
        Step::Continue
    }

    fn title(cursor: &mut Cursor<'_>, end: u8) -> Step {
        if !cursor.skip_title_content(end) {
            return Step::Fail;
        }
        if cursor.is_at_end() {
            return Step::Continue;
        }
        cursor.at += 1;
        _ = cursor.skip_space();
        if cursor.is_at_end() {
            Step::Found
        } else {
            Step::Fail
        }
    }
}
