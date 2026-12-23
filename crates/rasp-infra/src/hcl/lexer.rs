use crate::Error;
use crate::limit;
use crate::text::{Fault, Span, error, word_length};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ident,
    In,
    Number,
    OpenQuote,
    CloseQuote,
    OpenHeredoc,
    CloseHeredoc,
    Literal,
    Interpolation,
    Directive,
    TemplateEnd,
    BlockComment,
    LineComment,
    Newline,
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,
    OpenParen,
    CloseParen,
    Comma,
    Dot,
    Ellipsis,
    Colon,
    DoubleColon,
    Question,
    Assign,
    Arrow,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Invalid,
    End,
}

impl Kind {
    #[must_use]
    pub const fn opens(self) -> bool {
        matches!(
            self,
            Self::OpenBrace
                | Self::OpenBracket
                | Self::OpenParen
                | Self::Interpolation
                | Self::Directive
        )
    }

    #[must_use]
    pub const fn closes(self) -> bool {
        matches!(
            self,
            Self::CloseBrace | Self::CloseBracket | Self::CloseParen | Self::TemplateEnd
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy)]
enum Mode<'a> {
    Code { braces: usize },
    Quoted,
    Heredoc { marker: &'a str },
    Bare,
}

const OPERATORS: &[(&str, Kind)] = &[
    ("...", Kind::Ellipsis),
    ("::", Kind::DoubleColon),
    ("=>", Kind::Arrow),
    ("==", Kind::Equal),
    ("!=", Kind::NotEqual),
    ("<=", Kind::LessEqual),
    (">=", Kind::GreaterEqual),
    ("&&", Kind::And),
    ("||", Kind::Or),
    ("[", Kind::OpenBracket),
    ("]", Kind::CloseBracket),
    ("(", Kind::OpenParen),
    (")", Kind::CloseParen),
    (",", Kind::Comma),
    (".", Kind::Dot),
    (":", Kind::Colon),
    ("?", Kind::Question),
    ("=", Kind::Assign),
    ("!", Kind::Bang),
    ("+", Kind::Plus),
    ("-", Kind::Minus),
    ("*", Kind::Star),
    ("/", Kind::Slash),
    ("%", Kind::Percent),
    ("<", Kind::Less),
    (">", Kind::Greater),
];

struct Lexer<'a> {
    source: &'a str,
    offset: usize,
    tokens: Vec<Token>,
    modes: Vec<Mode<'a>>,
    faults: Vec<Fault>,
    seen: [usize; 4],
    open_comment: bool,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Error> {
    let (tokens, faults) = scan(source);
    first(source, &faults).map_or(Ok(tokens), Err)
}

pub(crate) fn first(source: &str, faults: &[Fault]) -> Option<Error> {
    faults
        .iter()
        .min_by_key(|fault| fault.span.start)
        .map(|fault| {
            let skipped = mark(source).min(fault.span.start);
            let code = source.get(skipped..).unwrap_or(source);
            error(code, fault.span.start - skipped, fault.message.clone())
        })
}

pub(crate) fn scan(source: &str) -> (Vec<Token>, Vec<Fault>) {
    run(source, mark(source), Mode::Code { braces: 0 })
}

pub(crate) fn mark(source: &str) -> usize {
    let mark = '\u{feff}';
    if source.starts_with(mark) {
        mark.len_utf8()
    } else {
        0
    }
}

pub fn lex_template(source: &str, span: Span) -> Result<Vec<Token>, Error> {
    let source = source.get(..span.end).unwrap_or(source);
    let (tokens, faults) = run(source, span.start, Mode::Bare);
    first(source, &faults).map_or(Ok(tokens), Err)
}

fn run(source: &str, offset: usize, mode: Mode<'_>) -> (Vec<Token>, Vec<Fault>) {
    let mut lexer = Lexer {
        source,
        offset,
        tokens: Vec::with_capacity((source.len() - offset) >> 2),
        modes: vec![mode],
        faults: Vec::new(),
        seen: [0; 4],
        open_comment: false,
    };
    lexer.run();
    (lexer.tokens, lexer.faults)
}

pub(crate) fn escapes(source: &str, span: Span) -> Vec<Fault> {
    let text = span.text(source);
    let mut faults = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        let tail = rest.get(at + 1..).unwrap_or_default();
        let start = span.end - tail.len() - 1;
        let (length, message) = escape(tail);
        if let Some(message) = message {
            faults.push(Fault {
                span: Span::new(start, start + 1 + length),
                message,
            });
        }
        rest = tail.get(length..).unwrap_or_default();
    }
    faults
}

fn escape(tail: &str) -> (usize, Option<String>) {
    let digits = match tail.chars().next() {
        Some('n' | 'r' | 't' | '"' | '\\') => return (1, None),
        Some('u') => 4,
        Some('U') => 8,
        Some(character) => {
            return (
                character.len_utf8(),
                Some("this escape sequence is not known".to_owned()),
            );
        }
        None => return (0, Some("this escape sequence is not complete".to_owned())),
    };
    let hex: usize = tail
        .bytes()
        .skip(1)
        .take(digits)
        .take_while(u8::is_ascii_hexdigit)
        .count();
    if hex < digits {
        let message = format!("this escape sequence needs {digits} hexadecimal digits");
        return (hex + 1, Some(message));
    }
    let valid = tail
        .get(1..=digits)
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .and_then(char::from_u32)
        .is_some();
    let message = (!valid).then(|| "this escape sequence is not a character".to_owned());
    (digits + 1, message)
}

fn is_ident_start(character: char) -> bool {
    if character.is_ascii() {
        character == '_' || character.is_ascii_alphabetic()
    } else {
        unicode_ident::is_xid_start(character)
    }
}

fn is_ident_continue(character: char) -> bool {
    character == '-' || unicode_ident::is_xid_continue(character)
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        self.source.get(self.offset..).unwrap_or_default()
    }

    fn push(&mut self, kind: Kind, length: usize) {
        let start = self.offset;
        self.offset += length;
        self.tokens.push(Token {
            kind,
            span: Span::new(start, self.offset),
        });
    }

    fn fault(&mut self, at: usize, length: usize, message: impl Into<String>) {
        self.faults.push(Fault {
            span: Span::new(at, at + length),
            message: message.into(),
        });
    }

    fn run(&mut self) {
        while !self.rest().is_empty() && !limit::step() {
            match self.modes.last().copied() {
                Some(Mode::Quoted) => self.quoted(),
                Some(Mode::Heredoc { marker }) => self.heredoc(marker),
                Some(Mode::Bare) => self.bare(),
                Some(Mode::Code { .. }) | None => self.code(),
            }
        }
        self.push(Kind::End, 0);
    }

    fn code(&mut self) {
        let rest = self.rest();
        let mut bytes = rest.bytes();
        let blank = bytes.position(|byte| byte != b' ' && byte != b'\t');
        let blank = blank.unwrap_or(rest.len());
        if blank > 0 {
            self.offset += blank;
            return;
        }
        let newline = if rest.starts_with('\n') {
            1
        } else if rest.starts_with("\r\n") {
            2
        } else {
            0
        };
        if newline > 0 {
            self.push(Kind::Newline, newline);
            return;
        }
        if rest.starts_with('#') || rest.starts_with("//") {
            let length = rest.find('\n').unwrap_or(rest.len());
            let text = rest.get(..length).unwrap_or(rest);
            let length = text.strip_suffix('\r').unwrap_or(text).len();
            self.push(Kind::LineComment, length);
            return;
        }
        if !self.open_comment
            && let Some(body) = rest.strip_prefix("/*")
        {
            if let Some(length) = body.find("*/") {
                self.push(Kind::BlockComment, length + 4);
                return;
            }
            self.open_comment = true;
        }
        let Some(first) = rest.chars().next() else {
            return;
        };
        if is_ident_start(first) {
            let length = word_length(rest, true, is_ident_continue);
            self.push(Kind::Ident, length);
            return;
        }
        if first.is_ascii_digit() {
            self.number();
            return;
        }
        if first == '"' {
            self.push(Kind::OpenQuote, 1);
            self.modes.push(Mode::Quoted);
            return;
        }
        if self.open_heredoc() || self.brace(rest) {
            return;
        }
        for (text, kind) in OPERATORS {
            if rest.starts_with(text) {
                self.push(*kind, text.len());
                return;
            }
        }
        self.invalid(first);
    }

    fn invalid(&mut self, character: char) {
        let group = match character {
            '\'' => 0,
            '`' => 1,
            ';' => 2,
            '&' | '|' | '^' | '~' => 3,
            _ => usize::MAX,
        };
        let seen = self.seen.get_mut(group).map_or(0, |seen| {
            *seen += 1;
            *seen
        });
        let known = match group {
            0 | 1 => !matches!(seen, 1 | 3),
            2 => seen > 1,
            _ => seen > 4,
        };
        if !known {
            self.fault(
                self.offset,
                character.len_utf8(),
                format!("the character {character:?} has no meaning here"),
            );
        }
        self.push(Kind::Invalid, character.len_utf8());
    }

    fn number(&mut self) {
        let bytes = self.rest().as_bytes();
        let digits = |from: usize| {
            bytes
                .iter()
                .skip(from)
                .take_while(|byte| matches!(byte, b'0'..=b'9' | b'.'))
                .enumerate()
                .filter(|(_, byte)| **byte != b'.')
                .last()
                .map_or(0, |(index, _)| index + 1)
        };
        let mut length = digits(0);
        if matches!(bytes.get(length), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(length + 1), Some(b'+' | b'-')));
            let start = length + 1 + sign;
            if bytes.get(start).is_some_and(u8::is_ascii_digit) {
                length = start + digits(start);
            }
        }
        self.push(Kind::Number, length);
    }

    fn open_heredoc(&mut self) -> bool {
        let rest = self.rest();
        let Some(after) = rest.strip_prefix("<<") else {
            return false;
        };
        let after = after.strip_prefix('-').unwrap_or(after);
        if !after.starts_with(is_ident_start) {
            return false;
        }
        let length = after
            .find(|character| !is_ident_continue(character))
            .unwrap_or(after.len());
        let (marker, tail) = after.split_at_checked(length).unwrap_or((after, ""));
        let tail = tail.strip_prefix('\r').unwrap_or(tail);
        let Some(body) = tail.strip_prefix('\n') else {
            return false;
        };
        self.push(Kind::OpenHeredoc, rest.len() - body.len());
        self.modes.push(Mode::Heredoc { marker });
        true
    }

    fn brace(&mut self, rest: &str) -> bool {
        let nested = self.modes.len() > 1;
        let Some(Mode::Code { braces }) = self.modes.last_mut() else {
            return false;
        };
        if rest.starts_with('{') {
            *braces += 1;
            self.push(Kind::OpenBrace, 1);
        } else if nested && *braces == 0 && (rest.starts_with('}') || rest.starts_with("~}")) {
            _ = self.modes.pop();
            self.push(Kind::TemplateEnd, if rest.starts_with('}') { 1 } else { 2 });
        } else if rest.starts_with('}') {
            *braces = braces.saturating_sub(1);
            self.push(Kind::CloseBrace, 1);
        } else if rest.starts_with("~}") {
            self.push(Kind::TemplateEnd, 2);
        } else {
            return false;
        }
        true
    }

    fn sequence(&mut self) -> bool {
        let rest = self.rest();
        let kind = if rest.starts_with("${") {
            Kind::Interpolation
        } else if rest.starts_with("%{") {
            Kind::Directive
        } else {
            return false;
        };
        let trimmed = rest.as_bytes().get(2) == Some(&b'~');
        self.push(kind, if trimmed { 3 } else { 2 });
        self.modes.push(Mode::Code { braces: 0 });
        true
    }

    fn quoted(&mut self) {
        let rest = self.rest();
        if rest.starts_with('"') {
            self.push(Kind::CloseQuote, 1);
            _ = self.modes.pop();
            return;
        }
        if self.sequence() {
            return;
        }
        let bytes = rest.as_bytes();
        let mut length = 0;
        loop {
            match bytes.get(length..).unwrap_or_default() {
                [] | [b'$' | b'%' | b'\\'] | [b'"', ..] | [b'$' | b'%', b'{', ..] => break,
                [b'$', b'$', b'{', ..] | [b'%', b'%', b'{', ..] => length += 3,
                [b'\\', b'"' | b'\\', ..] => length += 2,
                [b'\n' | b'\r', ..] => {
                    let ends = bytes
                        .iter()
                        .skip(length)
                        .take_while(|byte| matches!(byte, b'\n' | b'\r'))
                        .count();
                    self.line_end(length, ends);
                    length += ends;
                }
                _ => length += 1,
            }
        }
        if length == 0 {
            self.push(Kind::Invalid, 1);
        } else {
            self.push(Kind::Literal, length);
        }
    }

    fn line_end(&mut self, at: usize, length: usize) {
        self.fault(
            self.offset + at,
            length,
            "a quoted string must end on the line where it starts",
        );
    }

    fn bare(&mut self) {
        if self.sequence() {
            return;
        }
        let bytes = self.rest().as_bytes();
        let mut length = 0;
        loop {
            match bytes.get(length..).unwrap_or_default() {
                [] | [b'$' | b'%', b'{', ..] => break,
                [b'$', b'$', b'{', ..] | [b'%', b'%', b'{', ..] => length += 3,
                _ => length += 1,
            }
        }
        self.push(Kind::Literal, length);
    }

    fn heredoc(&mut self, marker: &str) {
        let line_start = self
            .source
            .get(..self.offset)
            .is_some_and(|before| before.ends_with('\n'));
        if line_start && let Some(length) = closing(self.rest(), marker) {
            self.push(Kind::CloseHeredoc, length);
            _ = self.modes.pop();
            return;
        }
        if self.sequence() {
            return;
        }
        let rest = self.rest();
        let bytes = rest.as_bytes();
        let mut length = 0;
        loop {
            let tail = bytes.get(length..).unwrap_or_default();
            match tail {
                [b'$', b'$', b'{', ..] | [b'%', b'%', b'{', ..] => length += 3,
                [] | [b'$' | b'%', b'{', ..] => break,
                [b'\n', ..] => {
                    length += 1;
                    if rest
                        .get(length..)
                        .is_some_and(|line| closing(line, marker).is_some())
                    {
                        break;
                    }
                }
                _ => length += 1,
            }
        }
        self.push(Kind::Literal, length);
    }
}

fn closing(line: &str, marker: &str) -> Option<usize> {
    let tail = line.trim_start_matches([' ', '\t']).strip_prefix(marker)?;
    let tail = tail.trim_start_matches([' ', '\t']);
    (tail.starts_with('\n') || tail.starts_with("\r\n")).then(|| line.len() - tail.len())
}
