/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use super::blocks::Line;
use super::link::Cursor;
use crate::text::span;
use std::borrow::Cow;

pub(super) fn code_spans(input: &str, lines: &[Line], mut report: impl FnMut(usize, usize, usize)) {
    if !lines
        .iter()
        .any(|line| span(input, line.start, line.end).contains('`'))
    {
        return;
    }
    let text = joined_text(input, lines);
    let mut spans = InlineScanner {
        cursor: Cursor { text: &text, at: 0 },
        brackets: Vec::new(),
        disallowed_below: 0,
        unclosed_ticks: Vec::new(),
    };
    let mut rest = lines.iter();
    let mut line = rest.next();
    let mut line_offset = 0;
    let mut to_input = |offset: usize| {
        while let Some(current) = line
            && offset - line_offset > current.end - current.start
        {
            line_offset += current.end - current.start + 1;
            line = rest.next();
        }
        line.map_or(input.len(), |current| current.start + offset - line_offset)
    };
    while let Some((start, end, ticks)) = spans.next_code_span() {
        report(to_input(start), to_input(end - 1) + 1, ticks);
    }
}

fn joined_text<'a>(input: &'a str, lines: &[Line]) -> Cow<'a, [u8]> {
    let bytes = |line: &Line| span(input, line.start, line.end).as_bytes();
    if let [line] = lines {
        return Cow::Borrowed(bytes(line));
    }
    let mut text = Vec::with_capacity(lines.iter().map(|line| line.end - line.start + 1).sum());
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push(b'\n');
        }
        text.extend_from_slice(bytes(line));
    }
    Cow::Owned(text)
}

struct InlineScanner<'t> {
    cursor: Cursor<'t>,
    brackets: Vec<Bracket>,
    disallowed_below: usize,
    unclosed_ticks: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bracket {
    Link,
    Image,
}

impl InlineScanner<'_> {
    fn next_code_span(&mut self) -> Option<(usize, usize, usize)> {
        while let Some(byte) = self.cursor.peek() {
            match byte {
                b'`' => {
                    let start = self.cursor.at;
                    let ticks = self.cursor.skip(|byte| byte == b'`');
                    if self.skip_code_span(ticks) {
                        return Some((start, self.cursor.at, ticks));
                    }
                }
                b'\\' => {
                    self.cursor.at += 1;
                    if self
                        .cursor
                        .peek()
                        .is_some_and(|next| next == b'\n' || next.is_ascii_punctuation())
                    {
                        self.cursor.at += 1;
                    }
                }
                b'<' => self.skip_angle(),
                b'!' => {
                    self.cursor.at += 1;
                    if self.cursor.next_is(b'[') {
                        self.brackets.push(Bracket::Image);
                    }
                }
                b'[' => {
                    self.cursor.at += 1;
                    self.brackets.push(Bracket::Link);
                }
                b']' => self.close_bracket(),
                _ => {
                    _ = self
                        .cursor
                        .skip(|byte| !matches!(byte, b'`' | b'\\' | b'<' | b'!' | b'[' | b']'));
                }
            }
        }
        None
    }

    fn skip_code_span(&mut self, ticks: usize) -> bool {
        if self.unclosed_ticks.contains(&ticks) {
            return false;
        }
        let mut cursor = self.cursor;
        while cursor.find_byte(b'`').is_some() {
            if cursor.skip(|byte| byte == b'`') == ticks {
                self.cursor = cursor;
                return true;
            }
        }
        self.unclosed_ticks.push(ticks);
        false
    }

    fn close_bracket(&mut self) {
        self.cursor.at += 1;
        let Some(bracket) = self.brackets.pop() else {
            return;
        };
        let depth = self.brackets.len();
        let allowed = bracket == Bracket::Image || depth >= self.disallowed_below;
        self.disallowed_below = self.disallowed_below.min(depth);
        if !allowed {
            return;
        }
        let mut cursor = self.cursor;
        if cursor.skip_inline_destination() {
            self.cursor = cursor;
            if bracket == Bracket::Link {
                self.disallowed_below = depth;
            }
        }
    }

    fn skip_angle(&mut self) {
        self.cursor.at += 1;
        for skip in [skip_autolink, skip_html] {
            let mut cursor = self.cursor;
            if skip(&mut cursor) {
                self.cursor = cursor;
                return;
            }
        }
    }
}

pub(super) fn skip_autolink(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.at;
    if cursor.find_byte(b'>').is_none() {
        return false;
    }
    let content = cursor.text.get(start..cursor.at);
    cursor.at += 1;
    content.is_some_and(|content| is_uri(content) || is_email(content))
}

fn is_uri(content: &[u8]) -> bool {
    let Some(colon) = content.iter().position(|&byte| byte == b':') else {
        return false;
    };
    let (scheme, rest) = content.split_at(colon);
    matches!(scheme.len(), 2..=32)
        && scheme.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
        && !rest
            .iter()
            .any(|byte| matches!(byte, b'<' | b'>' | 1..=b' '))
}

fn is_email(content: &[u8]) -> bool {
    let mut parts = content.splitn(2, |&byte| byte == b'@');
    let (Some(local), Some(domain)) = (parts.next(), parts.next()) else {
        return false;
    };
    let is_local =
        |&byte: &u8| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte);
    !local.is_empty()
        && local.iter().all(is_local)
        && domain.split(|&byte| byte == b'.').all(is_domain_label)
}

fn is_domain_label(label: &[u8]) -> bool {
    matches!(label.len(), 1..=63)
        && label
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && label.first() != Some(&b'-')
        && label.last() != Some(&b'-')
}

pub(super) fn skip_html(cursor: &mut Cursor<'_>) -> bool {
    match cursor.peek() {
        Some(byte) if byte.is_ascii_alphabetic() => skip_open_tag(cursor),
        Some(b'/') => {
            cursor.at += 1;
            let letters = cursor.skip(|byte| byte.is_ascii_alphabetic());
            _ = cursor.skip(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
            _ = cursor.skip_space();
            letters > 0 && cursor.next_is(b'>')
        }
        Some(b'?') => {
            cursor.at += 1;
            while cursor.find_byte(b'?').is_some_and(|count| count > 0) {
                cursor.at += 1;
                if cursor.next_is(b'>') {
                    return true;
                }
            }
            false
        }
        Some(b'!') => {
            cursor.at += 1;
            match cursor.peek() {
                Some(b'-') => skip_comment(cursor),
                Some(b'[') => cursor.next_are(b"[CDATA[") && skip_past(cursor, b"]]>"),
                Some(byte) if byte.is_ascii_alphabetic() => {
                    _ = cursor.skip(|byte| byte.is_ascii_alphabetic());
                    cursor.skip_space() > 0 && skip_past(cursor, b">")
                }
                _ => false,
            }
        }
        _ => false,
    }
}

fn skip_past(cursor: &mut Cursor<'_>, end: &[u8]) -> bool {
    let Some(&first) = end.first() else {
        return false;
    };
    while cursor.find_byte(first).is_some() {
        if cursor.next_are(end) {
            return true;
        }
        cursor.at += 1;
    }
    false
}

fn skip_comment(cursor: &mut Cursor<'_>) -> bool {
    cursor.next_are(b"--")
        && (cursor.next_is(b'>') || cursor.next_are(b"->") || skip_past(cursor, b"-->"))
}

fn skip_open_tag(cursor: &mut Cursor<'_>) -> bool {
    let starts_name = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b':');
    _ = cursor.skip(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    let mut spaces = cursor.skip_space();
    while spaces > 0 && cursor.skip(starts_name) > 0 {
        _ = cursor
            .skip(|byte| starts_name(byte) || byte.is_ascii_digit() || matches!(byte, b'.' | b'-'));
        spaces = cursor.skip_space();
        if cursor.next_is(b'=') {
            _ = cursor.skip_space();
            if !skip_attribute_value(cursor) {
                return false;
            }
            spaces = cursor.skip_space();
        }
    }
    _ = cursor.next_is(b'/');
    cursor.next_is(b'>')
}

fn skip_attribute_value(cursor: &mut Cursor<'_>) -> bool {
    match cursor.peek() {
        Some(quote @ (b'\'' | b'"')) => {
            cursor.at += 1;
            let found = cursor.find_byte(quote).is_some();
            cursor.at += 1;
            found
        }
        _ => cursor
            .find(|byte| {
                super::super::text::is_space(byte)
                    || matches!(byte, b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
            })
            .is_some_and(|count| count > 0),
    }
}
