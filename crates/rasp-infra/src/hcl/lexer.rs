use crate::Error;
use crate::text::{Span, error};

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
    Quoted { open: usize },
    Heredoc { marker: &'a str, open: usize },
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
}

pub fn lex(source: &str) -> Result<Vec<Token>, Error> {
    let offset = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut lexer = Lexer {
        source,
        offset,
        tokens: Vec::with_capacity(source.len() >> 2),
        modes: vec![Mode::Code { braces: 0 }],
    };
    lexer.run()?;
    Ok(lexer.tokens)
}

pub fn lex_template(source: &str, span: Span) -> Result<Vec<Token>, Error> {
    let mut lexer = Lexer {
        source: source.get(..span.end).unwrap_or(source),
        offset: span.start,
        tokens: Vec::new(),
        modes: vec![Mode::Bare],
    };
    lexer.run()?;
    Ok(lexer.tokens)
}

fn is_ident_start(character: char) -> bool {
    character == '_' || unicode_ident::is_xid_start(character)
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

    fn error(&self, offset: usize, message: impl Into<String>) -> Error {
        error(self.source, offset, message)
    }

    fn run(&mut self) -> Result<(), Error> {
        while !self.rest().is_empty() {
            match self.modes.last().copied() {
                Some(Mode::Quoted { open }) => self.quoted(open)?,
                Some(Mode::Heredoc { marker, open }) => self.heredoc(marker, open)?,
                Some(Mode::Bare) => self.bare(),
                Some(Mode::Code { .. }) | None => self.code()?,
            }
        }
        for mode in self.modes.iter().rev() {
            match mode {
                Mode::Quoted { open } => {
                    return Err(self.error(*open, "this string has no closing quote"));
                }
                Mode::Heredoc { open, marker } => {
                    return Err(self.error(
                        *open,
                        format!("this heredoc has no closing `{marker}` on a line of its own"),
                    ));
                }
                Mode::Code { .. } | Mode::Bare => {}
            }
        }
        self.push(Kind::End, 0);
        Ok(())
    }

    fn code(&mut self) -> Result<(), Error> {
        let rest = self.rest();
        let blank = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if blank > 0 {
            self.offset += blank;
            return Ok(());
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
            return Ok(());
        }
        if rest.starts_with('#') || rest.starts_with("//") {
            let length = rest.find('\n').unwrap_or(rest.len());
            let text = rest.get(..length).unwrap_or(rest);
            let length = text.strip_suffix('\r').unwrap_or(text).len();
            self.push(Kind::LineComment, length);
            return Ok(());
        }
        if let Some(body) = rest.strip_prefix("/*") {
            let Some(length) = body.find("*/") else {
                return Err(self.error(self.offset, "this comment has no closing `*/`"));
            };
            self.push(Kind::BlockComment, length + 4);
            return Ok(());
        }
        let Some(first) = rest.chars().next() else {
            return Ok(());
        };
        if is_ident_start(first) {
            let length = rest
                .find(|character| !is_ident_continue(character))
                .unwrap_or(rest.len());
            self.push(Kind::Ident, length);
            return Ok(());
        }
        if first.is_ascii_digit() {
            return self.number();
        }
        if first == '"' {
            let open = self.offset;
            self.push(Kind::OpenQuote, 1);
            self.modes.push(Mode::Quoted { open });
            return Ok(());
        }
        if self.open_heredoc() || self.brace(rest) {
            return Ok(());
        }
        for (text, kind) in OPERATORS {
            if rest.starts_with(text) {
                self.push(*kind, text.len());
                return Ok(());
            }
        }
        Err(self.error(
            self.offset,
            format!("the character {first:?} has no meaning here"),
        ))
    }

    fn number(&mut self) -> Result<(), Error> {
        let bytes = self.rest().as_bytes();
        let digits = |from: usize| {
            bytes
                .iter()
                .skip(from)
                .take_while(|byte| byte.is_ascii_digit())
                .count()
        };
        let mut length = digits(0);
        let mut points = 0;
        while bytes.get(length) == Some(&b'.') && digits(length + 1) > 0 {
            length += 1 + digits(length + 1);
            points += 1;
        }
        if points > 1 {
            return Err(self.error(self.offset, "a number has at most one decimal point"));
        }
        if matches!(bytes.get(length), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(length + 1), Some(b'+' | b'-')));
            let exponent = digits(length + 1 + sign);
            if exponent > 0 {
                length += 1 + sign + exponent;
                if bytes.get(length) == Some(&b'.') && digits(length + 1) > 0 {
                    return Err(self.error(self.offset, "an exponent has no decimal point"));
                }
            }
        }
        self.push(Kind::Number, length);
        Ok(())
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
        let open = self.offset;
        self.push(Kind::OpenHeredoc, rest.len() - body.len());
        self.modes.push(Mode::Heredoc { marker, open });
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

    fn quoted(&mut self, open: usize) -> Result<(), Error> {
        let rest = self.rest();
        if rest.starts_with('"') {
            self.push(Kind::CloseQuote, 1);
            _ = self.modes.pop();
            return Ok(());
        }
        if self.sequence() {
            return Ok(());
        }
        let bytes = rest.as_bytes();
        let mut length = 0;
        loop {
            let tail = bytes.get(length..).unwrap_or_default();
            match tail {
                [] => return Err(self.error(open, "this string has no closing quote")),
                [b'\n', ..] => {
                    return Err(
                        self.error(open, "a quoted string must end on the line where it starts")
                    );
                }
                [b'$', b'$', b'{', ..] | [b'%', b'%', b'{', ..] => length += 3,
                [b'"', ..] | [b'$' | b'%', b'{', ..] => break,
                [b'\\', ..] => length += self.escape(length)?,
                _ => length += 1,
            }
        }
        self.push(Kind::Literal, length);
        Ok(())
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

    fn escape(&self, at: usize) -> Result<usize, Error> {
        let tail = self.rest().as_bytes().get(at + 1..).unwrap_or_default();
        let digits = match tail.first() {
            Some(b'n' | b'r' | b't' | b'"' | b'\\') => return Ok(2),
            Some(b'u') => 4,
            Some(b'U') => 8,
            _ => return Err(self.error(self.offset + at, "this escape sequence is not known")),
        };
        let valid = tail
            .get(1..=digits)
            .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
        if valid {
            Ok(digits + 2)
        } else {
            Err(self.error(
                self.offset + at,
                format!("this escape sequence needs {digits} hexadecimal digits"),
            ))
        }
    }

    fn heredoc(&mut self, marker: &str, open: usize) -> Result<(), Error> {
        let line_start = self
            .source
            .get(..self.offset)
            .is_some_and(|before| before.ends_with('\n'));
        if line_start && let Some(length) = closing(self.rest(), marker) {
            self.push(Kind::CloseHeredoc, length);
            _ = self.modes.pop();
            return Ok(());
        }
        if self.sequence() {
            return Ok(());
        }
        let rest = self.rest();
        let bytes = rest.as_bytes();
        let mut length = 0;
        loop {
            let tail = bytes.get(length..).unwrap_or_default();
            match tail {
                [] => {
                    return Err(self.error(
                        open,
                        format!("this heredoc has no closing `{marker}` on a line of its own"),
                    ));
                }
                [b'$', b'$', b'{', ..] | [b'%', b'%', b'{', ..] => length += 3,
                [b'$' | b'%', b'{', ..] => break,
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
        Ok(())
    }
}

fn closing(line: &str, marker: &str) -> Option<usize> {
    let tail = line.trim_start_matches([' ', '\t']).strip_prefix(marker)?;
    let tail = tail.trim_start_matches([' ', '\t']);
    (tail.starts_with('\n') || tail.starts_with("\r\n")).then(|| line.len() - tail.len())
}
