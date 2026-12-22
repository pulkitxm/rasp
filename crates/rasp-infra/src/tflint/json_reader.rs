use super::json::{Json, Member, Problem, first};
use crate::hcl::ast::Name;
use crate::limit;
use crate::text::Span;

const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,
    Comma,
    Colon,
    Equal,
    Text,
    Number,
    Word,
    Invalid,
    End,
}

#[derive(Debug, Clone, Copy)]
struct Token {
    kind: Kind,
    span: Span,
}

fn scan(text: &str) -> Vec<Token> {
    let mut tokens = Vec::with_capacity(text.len() >> 3);
    let mut at = 0;
    loop {
        let rest = text.get(at..).unwrap_or_default();
        let rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        at = text.len() - rest.len();
        let Some(character) = rest.chars().next() else {
            break;
        };
        let length = |keep: fn(char) -> bool| {
            rest.find(|character| !keep(character))
                .unwrap_or(rest.len())
        };
        let (kind, length) = match character {
            '{' => (Kind::OpenBrace, 1),
            '}' => (Kind::CloseBrace, 1),
            '[' => (Kind::OpenBracket, 1),
            ']' => (Kind::CloseBracket, 1),
            ',' => (Kind::Comma, 1),
            ':' => (Kind::Colon, 1),
            '=' => (Kind::Equal, 1),
            '"' => {
                let tail = rest.get(1..).unwrap_or_default();
                let length = string_length(tail);
                let closed = tail.get(length..).is_some_and(|tail| tail.starts_with('"'));
                (Kind::Text, 1 + length + usize::from(closed))
            }
            '0'..='9' | '-' | '+' | '.' => (
                Kind::Number,
                length(|character| matches!(character, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')),
            ),
            'a'..='z' | 'A'..='Z' => (
                Kind::Word,
                length(|character| character.is_ascii_alphabetic() || character == '_'),
            ),
            other => (Kind::Invalid, other.len_utf8()),
        };
        tokens.push(Token {
            kind,
            span: Span::new(at, at + length),
        });
        at += length;
        if kind == Kind::Invalid || limit::step() {
            break;
        }
    }
    tokens.push(Token {
        kind: Kind::End,
        span: Span::new(at, at),
    });
    tokens
}

pub(super) fn string_length(text: &str) -> usize {
    let mut escaped = false;
    text.bytes()
        .position(|byte| {
            let ends = byte < b' ' || (!escaped && byte == b'"');
            escaped = !escaped && byte == b'\\';
            ends
        })
        .unwrap_or(text.len())
}

pub(super) fn decode(text: &str) -> Result<String, usize> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    let mut high = None;
    while let Some(character) = rest.chars().next() {
        rest = rest.get(character.len_utf8()..).unwrap_or_default();
        let mut unit = None;
        let decoded = if character == '\\' {
            let escape = rest.chars().next().unwrap_or('\\');
            rest = rest.get(escape.len_utf8()..).unwrap_or_default();
            match escape {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'b' => '\u{8}',
                'f' => '\u{c}',
                '"' | '\\' | '/' => escape,
                'u' => {
                    let code = rest
                        .get(..4)
                        .filter(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
                        .and_then(|hex| u32::from_str_radix(hex, 16).ok());
                    let Some(code) = code else {
                        return Err(text.len() - rest.len() + 4.min(rest.len() + 1));
                    };
                    rest = rest.get(4..).unwrap_or_default();
                    unit = Some(code);
                    char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
                }
                _ => return Err(text.len() - rest.len()),
            }
        } else {
            character
        };
        let pair = high
            .zip(unit.filter(|unit| (0xdc00..0xe000).contains(unit)))
            .and_then(|(high, low): (u32, u32)| {
                char::from_u32(0x1_0000 + ((high - 0xd800) << 10) + (low - 0xdc00))
            });
        if let Some(pair) = pair {
            _ = output.pop();
            output.push(pair);
        } else {
            output.push(decoded);
        }
        high = unit.filter(|unit| (0xd800..0xdc00).contains(unit));
    }
    Ok(output)
}

struct Reader<'a> {
    text: &'a str,
    shadow: &'a str,
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    problems: Vec<Problem>,
}

pub(super) fn parse<'a>(text: &'a str, shadow: &'a str) -> Result<Json<'a>, Vec<Problem>> {
    let mut reader = Reader {
        text,
        shadow,
        tokens: scan(text),
        at: 0,
        depth: 0,
        problems: Vec::new(),
    };
    let root = reader.current().span;
    let value = reader.value();
    if reader.problems.is_empty() && reader.current().kind != Kind::End {
        reader.wrong("expected the end of the file");
    }
    match value {
        Some(value) if reader.problems.is_empty() => {
            if matches!(value, Json::Array(..) | Json::Object(..)) {
                return Ok(value);
            }
            reader.report(value.span(), "the root must be an object");
        }
        Some(Json::Array(..) | Json::Object(..)) => {}
        _ => reader.report(first(root), "the root must be an object"),
    }
    reader.problems.sort_by_key(|(span, _)| span.start);
    reader.problems.dedup_by_key(|(span, _)| span.start);
    Err(reader.problems)
}

impl<'a> Reader<'a> {
    fn current(&self) -> Token {
        self.tokens
            .get(self.at)
            .or_else(|| self.tokens.last())
            .copied()
            .unwrap_or(Token {
                kind: Kind::End,
                span: Span::new(self.text.len(), self.text.len()),
            })
    }

    fn report(&mut self, span: Span, message: &str) {
        self.problems.push((span, message.to_owned()));
    }

    fn wrong(&mut self, message: &str) {
        self.report(self.current().span, message);
    }

    fn eat(&mut self, kind: Kind) -> bool {
        let found = self.current().kind == kind;
        self.at += usize::from(found);
        found
    }

    fn recover(&mut self, open: Kind, close: Kind) {
        let mut depth = 0_usize;
        loop {
            let kind = self.current().kind;
            if kind == Kind::End {
                return;
            }
            self.at += 1;
            if kind == open {
                depth += 1;
            } else if kind == close {
                if depth <= 1 {
                    return;
                }
                depth -= 1;
            }
        }
    }

    fn value(&mut self) -> Option<Json<'a>> {
        let token = self.current();
        if limit::step() {
            self.at = self.tokens.len();
            return None;
        }
        let word = token.span.text(self.text);
        let value = match token.kind {
            Kind::OpenBrace | Kind::OpenBracket => {
                if self.depth >= MAX_DEPTH {
                    self.wrong("the code is nested too deeply");
                    return None;
                }
                self.at += 1;
                self.depth += 1;
                let value = if token.kind == Kind::OpenBrace {
                    self.object(token.span)
                } else {
                    self.array(token.span)
                };
                self.depth -= 1;
                return value;
            }
            Kind::Text => self.string(token.span),
            Kind::Word => match word {
                "true" => Json::Bool(true, token.span),
                "false" => Json::Bool(false, token.span),
                _ => {
                    if word != "null" {
                        self.wrong("expected a JSON value");
                    }
                    Json::Null(token.span)
                }
            },
            Kind::Number => {
                if serde_json::from_str::<serde_json::Number>(word).is_err() {
                    self.wrong("this is not a JSON number");
                }
                Json::Number(word, token.span)
            }
            _ => {
                self.wrong("expected a JSON value");
                return None;
            }
        };
        self.at += 1;
        Some(value)
    }

    fn string(&mut self, span: Span) -> Json<'a> {
        let raw = span.text(self.text);
        let body = raw.strip_prefix('"').unwrap_or(raw);
        let length = string_length(body);
        let inside = Span::new(span.start + 1, span.start + 1 + length);
        let at = match decode(inside.text(self.text)) {
            Err(at) => Some(inside.start + at),
            Ok(_) if inside.end == span.end => Some(span.end),
            Ok(_) => None,
        };
        if let Some(at) = at {
            self.report(Span::new(at, at + 1), "this string is not valid");
        }
        let text = inside.text(self.shadow).trim_end_matches('\0');
        Json::Text(text, span)
    }

    fn array(&mut self, open: Span) -> Option<Json<'a>> {
        let mut items = Vec::new();
        while !self.eat(Kind::CloseBracket) {
            items.extend(self.value());
            let next = self.current();
            match next.kind {
                Kind::Comma => {
                    self.at += 1;
                    if self.current().kind == Kind::CloseBracket {
                        self.report(next.span, "a trailing comma is not allowed");
                        return None;
                    }
                }
                Kind::CloseBracket => {}
                Kind::End => {
                    self.report(open, "this list is never closed");
                    return None;
                }
                _ => {
                    self.recover(Kind::OpenBracket, Kind::CloseBracket);
                    self.wrong("expected `,` or `]` before this place");
                    return None;
                }
            }
        }
        Some(Json::Array(items, Span::new(open.start, self.last())))
    }

    fn last(&self) -> usize {
        self.at
            .checked_sub(1)
            .and_then(|at| self.tokens.get(at))
            .map_or(0, |token| token.span.end)
    }

    fn name(&mut self) -> Option<Name<'a>> {
        let problems = self.problems.len();
        let start = first(self.current().span);
        let Some(key) = self.value() else {
            self.report(start, "expected a quoted name");
            return None;
        };
        if let Json::Text(text, span) = key
            && self.problems.len() == problems
        {
            return Some(Name { text, span });
        }
        self.report(key.span(), "expected a quoted name");
        None
    }

    fn object(&mut self, open: Span) -> Option<Json<'a>> {
        let mut members = Vec::new();
        while !self.eat(Kind::CloseBrace) {
            let name = self.name()?;
            if !self.eat(Kind::Colon) {
                self.wrong("expected `:`");
                self.recover(Kind::OpenBrace, Kind::CloseBrace);
                return None;
            }
            if let Some(value) = self.value() {
                members.push(Member { name, value });
            }
            let next = self.current();
            match next.kind {
                Kind::Comma => {
                    self.at += 1;
                    if self.current().kind == Kind::CloseBrace {
                        self.report(next.span, "a trailing comma is not allowed");
                        return None;
                    }
                }
                Kind::CloseBrace => {}
                Kind::End => {
                    self.report(open, "this object is never closed");
                    return None;
                }
                Kind::CloseBracket => {
                    self.at += 1;
                    self.wrong("expected `,` or `}` before this place");
                    return None;
                }
                _ => {
                    self.recover(Kind::OpenBrace, Kind::CloseBrace);
                    self.wrong("expected `,` or `}` before this place");
                    return None;
                }
            }
        }
        Some(Json::Object(members, Span::new(open.start, self.last())))
    }
}
