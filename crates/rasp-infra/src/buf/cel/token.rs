/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::antlr::{EOF, Input, Syntax, Token};

pub(super) const EQUALS: i32 = 1;
pub(super) const NOT_EQUALS: i32 = 2;
pub(super) const IN: i32 = 3;
pub(super) const LESS: i32 = 4;
pub(super) const LESS_EQUALS: i32 = 5;
pub(super) const GREATER_EQUALS: i32 = 6;
pub(super) const GREATER: i32 = 7;
pub(super) const AND: i32 = 8;
pub(super) const OR: i32 = 9;
pub(super) const LEFT_BRACKET: i32 = 10;
pub(super) const RIGHT_BRACKET: i32 = 11;
pub(super) const LEFT_BRACE: i32 = 12;
pub(super) const RIGHT_BRACE: i32 = 13;
pub(super) const LEFT_PAREN: i32 = 14;
pub(super) const RIGHT_PAREN: i32 = 15;
pub(super) const DOT: i32 = 16;
pub(super) const COMMA: i32 = 17;
pub(super) const MINUS: i32 = 18;
pub(super) const NOT: i32 = 19;
pub(super) const QUESTION: i32 = 20;
pub(super) const COLON: i32 = 21;
pub(super) const PLUS: i32 = 22;
pub(super) const STAR: i32 = 23;
pub(super) const SLASH: i32 = 24;
pub(super) const PERCENT: i32 = 25;
pub(super) const TRUE: i32 = 26;
pub(super) const FALSE: i32 = 27;
pub(super) const NULL: i32 = 28;
const WHITESPACE: i32 = 29;
const COMMENT: i32 = 30;
pub(super) const FLOAT: i32 = 31;
pub(super) const INT: i32 = 32;
pub(super) const UINT: i32 = 33;
pub(super) const STRING: i32 = 34;
pub(super) const BYTES: i32 = 35;
pub(super) const IDENTIFIER: i32 = 36;
pub(super) const ESCAPED: i32 = 37;

const MAX_ERRORS: usize = 100;

#[derive(Debug, Clone, Copy)]
enum Scan {
    Found(i32, usize),
    Dead(usize),
}

#[derive(Debug)]
pub(super) struct Tokens {
    chars: Rc<[char]>,
    at: usize,
    all: Vec<Token>,
    index: usize,
    ended: bool,
    pub(super) errors: Vec<Syntax>,
    reports: usize,
}

fn count(chars: &[char], accept: impl Fn(char) -> bool) -> usize {
    chars.iter().take_while(|found| accept(**found)).count()
}

fn is_word(found: char) -> bool {
    found.is_ascii_alphanumeric() || found == '_'
}

fn is_octal(found: char) -> bool {
    ('0'..='7').contains(&found)
}

fn tail(chars: &[char], from: usize) -> &[char] {
    chars.get(from..).unwrap_or_default()
}

fn escape(chars: &[char]) -> Result<usize, usize> {
    let wanted = |from: usize, size: usize, accept: fn(char) -> bool| {
        let found = count(tail(chars, from), accept).min(size);
        if found == size {
            Ok(from + size)
        } else {
            Err(from + found)
        }
    };
    match chars.get(1) {
        Some('a' | 'b' | 'f' | 'n' | 'r' | 't' | 'v' | '"' | '\'' | '\\' | '?' | '`') => Ok(2),
        Some('x' | 'X') => wanted(2, 2, |found| found.is_ascii_hexdigit()),
        Some('u') => wanted(2, 4, |found| found.is_ascii_hexdigit()),
        Some('U') => wanted(2, 8, |found| found.is_ascii_hexdigit()),
        Some('0'..='3') => wanted(2, 2, is_octal),
        _ => Err(1),
    }
}

fn plain(chars: &[char], quote: char, raw: bool) -> Scan {
    let mut at = 1;
    while let Some(found) = chars.get(at) {
        match found {
            _ if *found == quote => return Scan::Found(STRING, at + 1),
            '\n' | '\r' => return Scan::Dead(at),
            '\\' if !raw => match escape(tail(chars, at)) {
                Ok(size) => at += size,
                Err(size) => return Scan::Dead(at + size),
            },
            _ => at += 1,
        }
    }
    Scan::Dead(at)
}

fn triple(chars: &[char], quote: char, raw: bool) -> Option<usize> {
    let closes = |at: usize| count(tail(chars, at), |found| found == quote) >= 3;
    if !closes(0) {
        return None;
    }
    let mut at = 3;
    while let Some(found) = chars.get(at) {
        if closes(at) {
            return Some(at + 3);
        }
        at += if *found == '\\' && !raw {
            escape(tail(chars, at)).ok()?
        } else {
            1
        };
    }
    None
}

fn string(chars: &[char], raw: bool) -> Option<Scan> {
    let quote = *chars.first().filter(|found| matches!(found, '"' | '\''))?;
    Some(match triple(chars, quote, raw) {
        Some(size) => Scan::Found(STRING, size),
        None => plain(chars, quote, raw),
    })
}

fn prefixed(chars: &[char]) -> Option<(i32, usize)> {
    let bytes = usize::from(matches!(chars.first(), Some('b' | 'B')));
    let raw = usize::from(matches!(chars.get(bytes), Some('r' | 'R')));
    let kind = if bytes == 1 { BYTES } else { STRING };
    match string(tail(chars, bytes + raw), raw == 1)? {
        Scan::Found(_, size) => Some((kind, bytes + raw + size)),
        Scan::Dead(_) => None,
    }
}

fn word(chars: &[char]) -> Scan {
    if let Some((kind, size)) = prefixed(chars) {
        return Scan::Found(kind, size);
    }
    let size = count(chars, is_word);
    let text: String = chars.iter().take(size).collect();
    let kind = match text.as_str() {
        "in" => IN,
        "true" => TRUE,
        "false" => FALSE,
        "null" => NULL,
        _ => IDENTIFIER,
    };
    Scan::Found(kind, size)
}

fn exponent(chars: &[char]) -> usize {
    if !matches!(chars.first(), Some('e' | 'E')) {
        return 0;
    }
    let sign = usize::from(matches!(chars.get(1), Some('+' | '-')));
    let digits = count(tail(chars, 1 + sign), |found| found.is_ascii_digit());
    if digits == 0 { 0 } else { 1 + sign + digits }
}

fn number(chars: &[char]) -> Scan {
    let is_digit = |found: char| found.is_ascii_digit();
    let digits = count(chars, is_digit);
    if chars.first() == Some(&'0') && chars.get(1) == Some(&'x') {
        let hex = count(tail(chars, 2), |found| found.is_ascii_hexdigit());
        if hex > 0 {
            let unsigned = matches!(chars.get(2 + hex), Some('u' | 'U'));
            let kind = if unsigned { UINT } else { INT };
            return Scan::Found(kind, 2 + hex + usize::from(unsigned));
        }
    }
    let after = tail(chars, digits);
    if after.first() == Some(&'.') {
        let fraction = count(tail(after, 1), is_digit);
        if fraction > 0 {
            let size = digits + 1 + fraction;
            return Scan::Found(FLOAT, size + exponent(tail(chars, size)));
        }
    }
    match (after.first(), exponent(after)) {
        (_, size) if size > 0 => Scan::Found(FLOAT, digits + size),
        (Some('u' | 'U'), _) => Scan::Found(UINT, digits + 1),
        _ => Scan::Found(INT, digits),
    }
}

fn escaped(chars: &[char]) -> Scan {
    let is_part = |found| is_word(found) || matches!(found, '.' | '-' | '/' | ' ');
    let size = count(tail(chars, 1), is_part);
    if size > 0 && chars.get(1 + size) == Some(&'`') {
        Scan::Found(ESCAPED, size + 2)
    } else {
        Scan::Dead(1 + size)
    }
}

fn symbol(first: char, second: Option<char>) -> Scan {
    let equals = second == Some('=');
    let pair = |both: bool, kind: i32| {
        if both {
            Scan::Found(kind, 2)
        } else {
            Scan::Dead(1)
        }
    };
    match first {
        '=' => pair(equals, EQUALS),
        '&' => pair(second == Some('&'), AND),
        '|' => pair(second == Some('|'), OR),
        '!' if equals => Scan::Found(NOT_EQUALS, 2),
        '<' if equals => Scan::Found(LESS_EQUALS, 2),
        '>' if equals => Scan::Found(GREATER_EQUALS, 2),
        '!' => Scan::Found(NOT, 1),
        '<' => Scan::Found(LESS, 1),
        '>' => Scan::Found(GREATER, 1),
        '[' => Scan::Found(LEFT_BRACKET, 1),
        ']' => Scan::Found(RIGHT_BRACKET, 1),
        '{' => Scan::Found(LEFT_BRACE, 1),
        '}' => Scan::Found(RIGHT_BRACE, 1),
        '(' => Scan::Found(LEFT_PAREN, 1),
        ')' => Scan::Found(RIGHT_PAREN, 1),
        '.' => Scan::Found(DOT, 1),
        ',' => Scan::Found(COMMA, 1),
        '-' => Scan::Found(MINUS, 1),
        '?' => Scan::Found(QUESTION, 1),
        ':' => Scan::Found(COLON, 1),
        '+' => Scan::Found(PLUS, 1),
        '*' => Scan::Found(STAR, 1),
        '/' => Scan::Found(SLASH, 1),
        '%' => Scan::Found(PERCENT, 1),
        _ => Scan::Dead(0),
    }
}

fn is_space(found: char) -> bool {
    matches!(found, '\t' | ' ' | '\r' | '\n' | '\u{c}')
}

fn scan(chars: &[char]) -> Scan {
    let second = chars.get(1).copied();
    match chars.first().copied() {
        None => Scan::Found(EOF, 0),
        Some(first) if is_space(first) => Scan::Found(WHITESPACE, count(chars, is_space)),
        Some('/') if second == Some('/') => {
            Scan::Found(COMMENT, count(chars, |found| found != '\n'))
        }
        Some('0'..='9') => number(chars),
        Some('.') if second.is_some_and(|found| found.is_ascii_digit()) => number(chars),
        Some(first) if is_word(first) => word(chars),
        Some('"' | '\'') => string(chars, false).unwrap_or(Scan::Dead(0)),
        Some('`') => escaped(chars),
        Some(first) => symbol(first, second),
    }
}

impl Tokens {
    pub(super) fn new(chars: Rc<[char]>) -> Self {
        let mut tokens = Self {
            chars,
            at: 0,
            all: Vec::new(),
            index: 0,
            ended: false,
            errors: Vec::new(),
            reports: 0,
        };
        tokens.index = tokens.visible(0);
        tokens
    }

    fn slice(&self, from: usize, to: usize) -> String {
        self.chars
            .get(from..to.min(self.chars.len()))
            .unwrap_or_default()
            .iter()
            .collect()
    }

    fn fetch(&mut self) {
        while !self.ended {
            let start = self.at;
            match scan(tail(&self.chars, start)) {
                Scan::Found(kind, size) => {
                    self.at += size;
                    self.ended = kind == EOF;
                    let text = if self.ended {
                        "<EOF>".to_owned()
                    } else {
                        self.slice(start, self.at)
                    };
                    self.all.push(Token {
                        kind,
                        at: start,
                        text: text.into(),
                    });
                    return;
                }
                Scan::Dead(size) => {
                    let text = self.slice(start, start + size + 1);
                    let message = format!("token recognition error at: '{text}'");
                    self.report(Syntax { at: start, message });
                    self.at = (start + size + 1).min(self.chars.len());
                }
            }
        }
    }

    fn visible(&mut self, from: usize) -> usize {
        let mut index = from;
        loop {
            while self.all.len() <= index && !self.ended {
                self.fetch();
            }
            match self.all.get(index) {
                Some(token) if matches!(token.kind, WHITESPACE | COMMENT) => index += 1,
                Some(_) => return index,
                None => return self.all.len().saturating_sub(1),
            }
        }
    }
}

impl Input for Tokens {
    fn index(&self) -> usize {
        self.index
    }

    fn seek(&mut self, index: usize) {
        self.index = self.visible(index);
    }

    fn kind(&mut self) -> i32 {
        self.all.get(self.index).map_or(EOF, |token| token.kind)
    }

    fn second(&mut self) -> i32 {
        let index = self.visible(self.index + 1);
        self.all.get(index).map_or(EOF, |token| token.kind)
    }

    fn consume(&mut self) {
        self.index = self.visible(self.index + 1);
    }

    fn current(&mut self) -> Token {
        self.token(self.index)
    }

    fn previous(&self) -> Option<Token> {
        let before = self.all.get(..self.index)?;
        before
            .iter()
            .rfind(|token| !matches!(token.kind, WHITESPACE | COMMENT))
            .cloned()
    }

    fn token(&self, index: usize) -> Token {
        let end = Token {
            kind: EOF,
            at: self.chars.len(),
            text: "<EOF>".into(),
        };
        self.all.get(index).cloned().unwrap_or(end)
    }

    fn text(&self, start: usize, stop: usize) -> String {
        let chosen = self.all.get(start..=stop).unwrap_or_default();
        chosen
            .iter()
            .take_while(|token| token.kind != EOF)
            .map(|token| &*token.text)
            .collect()
    }

    fn report(&mut self, error: Syntax) -> bool {
        if self.reports < MAX_ERRORS {
            self.reports += 1;
            self.errors.push(error);
            true
        } else {
            false
        }
    }
}
