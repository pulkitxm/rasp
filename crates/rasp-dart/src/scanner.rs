use crate::ast::Scanned;
use crate::options::{Features, Version};
use crate::token::{Comment, CommentKind, LanguageVersionComment, Token, TokenId, TokenKind};
use crate::{Error, Result};

const UNTERMINATED_STRING: &str = "unterminated string literal";
const UNEXPECTED_SEPARATOR: &str =
    "digit separators ('_') in a number literal can only be placed between two digits";

pub(crate) fn scan(source: &str, features: &Features) -> Result<Scanned> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    if u32::try_from(source.len()).is_err() {
        return Err(Error::unsupported(0, "the file is too large"));
    }
    let mut scanner = Scanner {
        bytes: source.as_bytes(),
        source,
        at: 0,
        features: *features,
        tokens: Vec::with_capacity(source.len() / 4 + 2),
        groups: Vec::with_capacity(source.len() / 4 + 2),
        comments: Vec::new(),
        pending: 0,
        line_starts: vec![0],
        open: Vec::new(),
        language_version: None,
        in_header: true,
    };
    scanner.run()?;
    let eof = TokenId::new(scanner.tokens.len() - 1);
    scanner.tokens[eof.index()].next = eof;
    Ok(Scanned {
        source: source.to_owned(),
        line_starts: scanner.line_starts,
        tokens: scanner.tokens,
        comments: scanner.comments,
        language_version: scanner.language_version,
        first_token: TokenId::new(0),
        eof,
        groups: scanner.groups,
        features: scanner.features,
    })
}

#[derive(Clone, Copy)]
struct Quote {
    byte: u8,
    triple: bool,
}

#[derive(Clone, Copy)]
struct Open {
    kind: TokenKind,
    token: TokenId,
    string: Option<Quote>,
}

struct Scanner<'a> {
    bytes: &'a [u8],
    source: &'a str,
    at: usize,
    features: Features,
    tokens: Vec<Token>,
    groups: Vec<Option<TokenId>>,
    comments: Vec<Comment>,
    pending: usize,
    line_starts: Vec<u32>,
    open: Vec<Open>,
    language_version: Option<LanguageVersionComment>,
    in_header: bool,
}

const fn position(at: usize) -> u32 {
    at as u32
}

const fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$'
}

const fn is_identifier_part(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn simple_operator(rest: &[u8]) -> Option<(TokenKind, usize)> {
    use TokenKind as T;
    let found = match rest {
        [b'.', b'.', b'.', b'?', ..] => (T::PeriodPeriodPeriodQuestion, 4),
        [b'.', b'.', b'.', ..] => (T::PeriodPeriodPeriod, 3),
        [b'.', b'.', ..] => (T::PeriodPeriod, 2),
        [b'.', ..] => (T::Period, 1),
        [b',', ..] => (T::Comma, 1),
        [b':', ..] => (T::Colon, 1),
        [b'@', ..] => (T::At, 1),
        [b'#', ..] => (T::Hash, 1),
        [b'?', b'?', b'=', ..] => (T::QuestionQuestionEq, 3),
        [b'?', b'?', ..] => (T::QuestionQuestion, 2),
        [b'?', b'.', b'.', ..] => (T::QuestionPeriodPeriod, 3),
        [b'?', b'.', ..] => (T::QuestionPeriod, 2),
        [b'?', ..] => (T::Question, 1),
        [b'!', b'=', b'=', ..] => (T::BangEqEq, 3),
        [b'!', b'=', ..] => (T::BangEq, 2),
        [b'!', ..] => (T::Bang, 1),
        [b'+', b'+', ..] => (T::PlusPlus, 2),
        [b'+', b'=', ..] => (T::PlusEq, 2),
        [b'+', ..] => (T::Plus, 1),
        [b'-', b'-', ..] => (T::MinusMinus, 2),
        [b'-', b'=', ..] => (T::MinusEq, 2),
        [b'-', ..] => (T::Minus, 1),
        [b'*', b'=', ..] => (T::StarEq, 2),
        [b'*', ..] => (T::Star, 1),
        [b'/', b'=', ..] => (T::SlashEq, 2),
        [b'/', ..] => (T::Slash, 1),
        [b'~', b'/', b'=', ..] => (T::TildeSlashEq, 3),
        [b'~', b'/', ..] => (T::TildeSlash, 2),
        [b'~', ..] => (T::Tilde, 1),
        [b'%', b'=', ..] => (T::PercentEq, 2),
        [b'%', ..] => (T::Percent, 1),
        [b'&', b'&', ..] => (T::AmpAmp, 2),
        [b'&', b'=', ..] => (T::AmpEq, 2),
        [b'&', ..] => (T::Amp, 1),
        [b'|', b'|', ..] => (T::BarBar, 2),
        [b'|', b'=', ..] => (T::BarEq, 2),
        [b'|', ..] => (T::Bar, 1),
        [b'^', b'=', ..] => (T::CaretEq, 2),
        [b'^', ..] => (T::Caret, 1),
        _ => return None,
    };
    Some(found)
}

impl Scanner<'_> {
    fn byte(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    fn error<T>(&self, message: &str) -> Result<T> {
        Err(Error::syntax(position(self.at), message))
    }

    fn push(&mut self, kind: TokenKind, start: usize) -> TokenId {
        let id = TokenId::new(self.tokens.len());
        let previous = TokenId::new(self.tokens.len().saturating_sub(1));
        self.tokens.push(Token {
            kind,
            offset: position(start),
            end: position(self.at),
            first_comment: position(self.pending),
            comment_count: position(self.comments.len() - self.pending),
            next: TokenId::new(self.tokens.len() + 1),
            previous,
        });
        self.pending = self.comments.len();
        self.groups.push(None);
        self.in_header = self.in_header && kind == TokenKind::ScriptTag;
        id
    }

    fn operator(&mut self, kind: TokenKind, len: usize) -> TokenId {
        let start = self.at;
        self.at += len;
        self.push(kind, start)
    }

    fn run(&mut self) -> Result<()> {
        if self.bytes.starts_with(b"#!") {
            while !matches!(self.byte(0), None | Some(b'\n' | b'\r')) {
                self.at += 1;
            }
            _ = self.push(TokenKind::ScriptTag, 0);
        }
        while let Some(byte) = self.byte(0) {
            self.token(byte)?;
        }
        self.discard_open_angles();
        if let Some(open) = self.open.last() {
            let token = self.tokens[open.token.index()];
            let message = match open.kind {
                TokenKind::OpenParen => "expected to find ')'",
                TokenKind::OpenBracket => "expected to find ']'",
                _ => "expected to find '}'",
            };
            return Err(Error::syntax(token.offset, message));
        }
        _ = self.push(TokenKind::Eof, self.at);
        Ok(())
    }

    fn token(&mut self, byte: u8) -> Result<()> {
        match byte {
            b' ' | b'\t' | b'\r' => self.at += 1,
            b'\n' => {
                self.at += 1;
                self.line_starts.push(position(self.at));
            }
            b'r' if matches!(self.byte(1), Some(b'"' | b'\'')) => return self.raw_string(),
            b'"' | b'\'' => {
                let triple = self.byte(1) == Some(byte) && self.byte(2) == Some(byte);
                let start = self.at;
                self.at += if triple { 3 } else { 1 };
                return self.string_part(Quote { byte, triple }, start);
            }
            b'(' => _ = self.begin_group(TokenKind::OpenParen, 1, None),
            b'{' => _ = self.begin_group(TokenKind::OpenBrace, 1, None),
            b'[' => self.open_bracket(),
            b')' => return self.end_group(TokenKind::CloseParen, TokenKind::OpenParen),
            b']' => return self.end_group(TokenKind::CloseBracket, TokenKind::OpenBracket),
            b'}' => return self.end_group(TokenKind::CloseBrace, TokenKind::OpenBrace),
            b'<' => self.less_than(),
            b'>' => self.greater_than(),
            b'=' => return self.equals(),
            b';' => {
                _ = self.operator(TokenKind::Semicolon, 1);
                self.discard_open_angles();
            }
            b'/' if self.byte(1) == Some(b'/') => self.line_comment()?,
            b'/' if self.byte(1) == Some(b'*') => return self.block_comment(),
            b'0' if matches!(self.byte(1), Some(b'x' | b'X')) => return self.hexadecimal(),
            b'0'..=b'9' => return self.number(),
            b'.' if self.byte(1).is_some_and(|b| b.is_ascii_digit()) => return self.number(),
            _ if is_identifier_start(byte) => self.identifier(true),
            _ => {
                let Some((kind, len)) = simple_operator(&self.bytes[self.at..]) else {
                    return self.illegal_character();
                };
                if kind == TokenKind::BangEqEq {
                    return self.error("the '!==' operator is not supported");
                }
                _ = self.operator(kind, len);
            }
        }
        Ok(())
    }

    fn illegal_character(&self) -> Result<()> {
        let c = self.source[self.at..].chars().next().unwrap_or('\0');
        self.error(&format!("illegal character '{}'", c.escape_default()))
    }

    fn equals(&mut self) -> Result<()> {
        self.discard_open_angles();
        let (kind, len) = match (self.byte(1), self.byte(2)) {
            (Some(b'='), Some(b'=')) => {
                return self.error("the '===' operator is not supported");
            }
            (Some(b'='), _) => (TokenKind::EqEq, 2),
            (Some(b'>'), _) => (TokenKind::Arrow, 2),
            _ => (TokenKind::Eq, 1),
        };
        _ = self.operator(kind, len);
        Ok(())
    }

    fn open_bracket(&mut self) {
        if self.byte(1) == Some(b']') {
            if self.byte(2) == Some(b'=') {
                _ = self.operator(TokenKind::IndexEq, 3);
            } else {
                _ = self.operator(TokenKind::Index, 2);
            }
        } else {
            _ = self.begin_group(TokenKind::OpenBracket, 1, None);
        }
    }

    fn less_than(&mut self) {
        match (self.byte(1), self.byte(2)) {
            (Some(b'='), _) => _ = self.operator(TokenKind::LtEq, 2),
            (Some(b'<'), Some(b'=')) => _ = self.operator(TokenKind::LtLtEq, 3),
            (Some(b'<'), _) => _ = self.operator(TokenKind::LtLt, 2),
            _ => _ = self.begin_group(TokenKind::Lt, 1, None),
        }
    }

    fn greater_than(&mut self) {
        let mut count = 1;
        let most = if self.features.triple_shift { 3 } else { 2 };
        while count < most && self.byte(count) == Some(b'>') {
            count += 1;
        }
        let equal = self.byte(count) == Some(b'=');
        let kind = match (count, equal) {
            (1, false) => TokenKind::Gt,
            (1, true) => TokenKind::GtEq,
            (2, false) => TokenKind::GtGt,
            (2, true) => TokenKind::GtGtEq,
            (_, false) => TokenKind::GtGtGt,
            (_, true) => TokenKind::GtGtGtEq,
        };
        let token = self.operator(kind, count + usize::from(equal));
        if equal {
            return;
        }
        for left in (0..count).rev() {
            if self
                .open
                .last()
                .is_some_and(|open| open.kind == TokenKind::Lt)
                && let Some(open) = self.open.pop()
                && left == 0
            {
                self.groups[open.token.index()] = Some(token);
            }
        }
    }

    fn begin_group(&mut self, kind: TokenKind, len: usize, string: Option<Quote>) -> TokenId {
        let token = self.operator(kind, len);
        if !matches!(kind, TokenKind::Lt | TokenKind::OpenParen) {
            self.discard_open_angles();
        }
        self.open.push(Open {
            kind,
            token,
            string,
        });
        token
    }

    fn discard_open_angles(&mut self) {
        while self
            .open
            .last()
            .is_some_and(|open| open.kind == TokenKind::Lt)
        {
            _ = self.open.pop();
        }
    }

    fn end_group(&mut self, kind: TokenKind, opener: TokenKind) -> Result<()> {
        self.discard_open_angles();
        let Some(open) = self.open.pop() else {
            return self.error("unmatched closing bracket");
        };
        let interpolation = open.kind == TokenKind::InterpolationExpression;
        if open.kind != opener && !(interpolation && opener == TokenKind::OpenBrace) {
            return self.error("mismatched closing bracket");
        }
        let token = self.operator(kind, 1);
        self.groups[open.token.index()] = Some(token);
        match open.string {
            Some(quote) => self.string_part(quote, self.at),
            None => Ok(()),
        }
    }

    fn identifier(&mut self, allow_dollar: bool) {
        let start = self.at;
        while self
            .byte(0)
            .is_some_and(|b| is_identifier_part(b) || (allow_dollar && b == b'$'))
        {
            self.at += 1;
        }
        let text = &self.source[start..self.at];
        let keyword = if (2..=10).contains(&text.len()) {
            TokenKind::keyword(text)
        } else {
            None
        };
        let kind = match keyword {
            None | Some(TokenKind::KwType) => TokenKind::Identifier,
            Some(TokenKind::KwAugment) if !self.features.augmentations => TokenKind::Identifier,
            Some(keyword) => keyword,
        };
        if kind == TokenKind::KwThis {
            self.discard_open_angles();
        }
        _ = self.push(kind, start);
    }

    fn separated_digits(&mut self, is_digit: fn(&u8) -> bool) -> Result<bool> {
        let start = self.at;
        while self.byte(0).is_some_and(|b| is_digit(&b) || b == b'_') {
            self.at += 1;
        }
        let digits = &self.bytes[start..self.at];
        if digits.first() == Some(&b'_') || digits.last() == Some(&b'_') {
            return self.error(UNEXPECTED_SEPARATOR);
        }
        if digits.contains(&b'_') && !self.features.digit_separators {
            return self.error("this requires the 'digit-separators' language feature");
        }
        Ok(!digits.is_empty())
    }

    fn hexadecimal(&mut self) -> Result<()> {
        let start = self.at;
        self.at += 2;
        if !self.separated_digits(u8::is_ascii_hexdigit)? {
            return self.error("a hex digit (0-9 or A-F) must follow '0x'");
        }
        _ = self.push(TokenKind::Hexadecimal, start);
        Ok(())
    }

    fn number(&mut self) -> Result<()> {
        let start = self.at;
        let mut kind = TokenKind::Integer;
        _ = self.separated_digits(u8::is_ascii_digit)?;
        if self.byte(0) == Some(b'.') && self.byte(1).is_some_and(|b| b.is_ascii_digit()) {
            kind = TokenKind::Double;
            self.at += 1;
            _ = self.separated_digits(u8::is_ascii_digit)?;
        }
        if matches!(self.byte(0), Some(b'e' | b'E')) {
            kind = TokenKind::Double;
            self.at += 1;
            if matches!(self.byte(0), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !self.separated_digits(u8::is_ascii_digit)? {
                return self.error("numbers in exponential notation should have an exponent");
            }
        }
        _ = self.push(kind, start);
        Ok(())
    }

    fn raw_string(&mut self) -> Result<()> {
        let start = self.at;
        self.at += 1;
        let quote = self.byte(0).unwrap_or(b'"');
        let triple = self.byte(1) == Some(quote) && self.byte(2) == Some(quote);
        self.at += if triple { 3 } else { 1 };
        loop {
            match self.byte(0) {
                None => return self.error(UNTERMINATED_STRING),
                Some(b'\n' | b'\r') if !triple => return self.error(UNTERMINATED_STRING),
                Some(b'\n') => {
                    self.at += 1;
                    self.line_starts.push(position(self.at));
                }
                Some(byte) if byte == quote => {
                    if !triple {
                        self.at += 1;
                        break;
                    }
                    if self.byte(1) == Some(quote) && self.byte(2) == Some(quote) {
                        self.at += 3;
                        break;
                    }
                    self.at += 1;
                }
                Some(_) => self.at += 1,
            }
        }
        _ = self.push(TokenKind::String, start);
        Ok(())
    }

    fn hex_digits(&self, from: usize) -> usize {
        self.bytes
            .get(self.at + from..)
            .unwrap_or_default()
            .iter()
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count()
    }

    fn code_point(&self, from: usize, digits: usize) -> u32 {
        self.bytes
            .iter()
            .skip(self.at + from)
            .take(digits)
            .filter_map(|&byte| char::from(byte).to_digit(16))
            .fold(0, |value, digit| value * 16 + digit)
    }

    fn check_escape(&self) -> Result<()> {
        match (self.byte(0), self.byte(1)) {
            (Some(b'x'), _) if self.hex_digits(1) < 2 => {
                self.error("an escape sequence '\\x' must be followed by 2 hexadecimal digits")
            }
            (Some(b'u'), Some(b'{')) => {
                let digits = self.hex_digits(2);
                if !matches!(digits, 1..=6) || self.byte(2 + digits) != Some(b'}') {
                    return self.error(
                        "an escape sequence '\\u{' must be followed by 1 to 6 hexadecimal digits \
                         and a '}'",
                    );
                }
                if self.code_point(2, digits) > 0x10_FFFF {
                    return self.error("the escape sequence is not a valid Unicode code point");
                }
                Ok(())
            }
            (Some(b'u'), _) if self.hex_digits(1) < 4 => {
                self.error("an escape sequence '\\u' must be followed by 4 hexadecimal digits")
            }
            _ => Ok(()),
        }
    }

    fn string_part(&mut self, quote: Quote, start: usize) -> Result<()> {
        let mut start = start;
        loop {
            match self.byte(0) {
                None => return self.error(UNTERMINATED_STRING),
                Some(b'\n' | b'\r') if !quote.triple => return self.error(UNTERMINATED_STRING),
                Some(b'\n') => {
                    self.at += 1;
                    self.line_starts.push(position(self.at));
                }
                Some(b'\\') => {
                    self.at += 1;
                    if matches!(self.byte(0), Some(b'\n' | b'\r') | None) {
                        continue;
                    }
                    self.check_escape()?;
                    self.at += 1;
                }
                Some(b'$') => {
                    _ = self.push(TokenKind::String, start);
                    if self.byte(1) == Some(b'{') {
                        _ = self.begin_group(TokenKind::InterpolationExpression, 2, Some(quote));
                        return Ok(());
                    }
                    if !self
                        .byte(1)
                        .is_some_and(|b| is_identifier_part(b) && !b.is_ascii_digit())
                    {
                        return self.error(
                            "a '$' has special meaning inside a string, and must be followed by \
                             an identifier or an expression in curly braces ({})",
                        );
                    }
                    _ = self.operator(TokenKind::InterpolationIdentifier, 1);
                    self.identifier(false);
                    start = self.at;
                }
                Some(byte) if byte == quote.byte => {
                    if !quote.triple {
                        self.at += 1;
                        break;
                    }
                    if self.byte(1) == Some(byte) && self.byte(2) == Some(byte) {
                        self.at += 3;
                        break;
                    }
                    self.at += 1;
                }
                Some(_) => self.at += 1,
            }
        }
        _ = self.push(TokenKind::String, start);
        Ok(())
    }

    fn line_comment(&mut self) -> Result<()> {
        let start = self.at;
        while !matches!(self.byte(0), None | Some(b'\n' | b'\r')) {
            self.at += 1;
        }
        if self.in_header
            && let Some(version) = language_version(&self.source[start..self.at])
        {
            if version > Version::LATEST {
                return Err(Error::syntax(
                    position(start),
                    "the language version override can't specify a version greater than the \
                     latest known language version: 3.14",
                ));
            }
            self.features = self.features.for_version(version);
            self.language_version = Some(LanguageVersionComment {
                comment: position(self.comments.len()),
                major: version.major,
                minor: version.minor,
            });
        }
        self.comments.push(Comment {
            kind: CommentKind::SingleLine,
            offset: position(start),
            end: position(self.at),
        });
        Ok(())
    }

    fn block_comment(&mut self) -> Result<()> {
        let start = self.at;
        self.at += 2;
        let mut nesting = 1;
        while nesting > 0 {
            match (self.byte(0), self.byte(1)) {
                (None, _) => return self.error("unterminated multi-line comment"),
                (Some(b'*'), Some(b'/')) => {
                    nesting -= 1;
                    self.at += 2;
                }
                (Some(b'/'), Some(b'*')) => {
                    nesting += 1;
                    self.at += 2;
                }
                (Some(b'\n'), _) => {
                    self.at += 1;
                    self.line_starts.push(position(self.at));
                }
                _ => self.at += 1,
            }
        }
        self.comments.push(Comment {
            kind: CommentKind::MultiLine,
            offset: position(start),
            end: position(self.at),
        });
        Ok(())
    }
}

fn language_version(comment: &str) -> Option<Version> {
    let rest = comment.strip_prefix("//")?;
    if rest.starts_with('/') {
        return None;
    }
    let rest = rest.trim_start_matches(' ').strip_prefix("@dart")?;
    let rest = rest.trim_start_matches(' ').strip_prefix('=')?;
    let (major, minor) = rest
        .trim_start_matches(' ')
        .trim_end_matches(' ')
        .split_once('.')?;
    let digits = |text: &str| {
        let numeric = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        numeric.then(|| text.parse().unwrap_or(u32::MAX))
    };
    Some(Version::new(digits(major)?, digits(minor)?))
}
