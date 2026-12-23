use crate::number;
use crate::token::{Comment, Keyword, Lexed, SyntaxError, Token, TokenKind};

const ESCAPE_OUTSIDE_LITERAL: &str =
    "unicode escapes outside of literals and comments are not supported";

const START: u8 = 1;
const PART: u8 = 2;
const SPACE: u8 = 4;

const CLASSES: [u8; 256] = classes();

#[expect(clippy::cast_possible_truncation, reason = "the value is below 128")]
#[expect(clippy::indexing_slicing, reason = "evaluated when compiling")]
const fn classes() -> [u8; 256] {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 128 {
        let value = byte as u8;
        table[byte] = match value {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => START | PART,
            b'0'..=b'9' => PART,
            b' ' | b'\t' | b'\n' | b'\r' | 0x0c => SPACE,
            _ => 0,
        };
        byte += 1;
    }
    table
}

#[expect(
    clippy::indexing_slicing,
    reason = "the table has an entry for every byte"
)]
const fn class(byte: u8) -> u8 {
    CLASSES[byte as usize]
}

const fn is_currency(c: char) -> bool {
    matches!(c,
        '\u{a2}'..='\u{a5}' | '\u{58f}' | '\u{60b}' | '\u{7fe}' | '\u{7ff}' | '\u{9f2}'
        | '\u{9f3}' | '\u{9fb}' | '\u{af1}' | '\u{bf9}' | '\u{e3f}' | '\u{17db}'
        | '\u{20a0}'..='\u{20c0}' | '\u{a838}' | '\u{fdfc}' | '\u{fe69}' | '\u{ff04}'
        | '\u{ffe0}' | '\u{ffe1}' | '\u{ffe5}' | '\u{ffe6}' | '\u{11fdd}'..='\u{11fe0}'
        | '\u{1e2ff}' | '\u{1ecb0}')
}

const fn is_connector(c: char) -> bool {
    matches!(
        c,
        '\u{203f}' | '\u{2040}' | '\u{2054}' | '\u{fe33}' | '\u{fe34}' | '\u{fe4d}'
            ..='\u{fe4f}' | '\u{ff3f}'
    )
}

const fn is_ignorable(c: char) -> bool {
    matches!(c,
        '\0'..='\u{8}' | '\u{e}'..='\u{1b}' | '\u{7f}'..='\u{9f}' | '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}'
        | '\u{70f}' | '\u{890}' | '\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}'
        | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
        | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
        | '\u{e0001}' | '\u{e0020}'..='\u{e007f}')
}

const fn is_compatibility_letter(c: char) -> bool {
    matches!(
        c,
        '\u{37a}' | '\u{e33}' | '\u{eb3}' | '\u{2e2f}' | '\u{fc5e}'
            ..='\u{fc63}'
                | '\u{fdfa}'
                | '\u{fdfb}'
                | '\u{fe70}'
                | '\u{fe72}'
                | '\u{fe74}'
                | '\u{fe76}'
                | '\u{fe78}'
                | '\u{fe7a}'
                | '\u{fe7c}'
                | '\u{fe7e}'
                | '\u{ff9e}'
                | '\u{ff9f}'
    )
}

const fn is_symbol_or_digit(c: char) -> bool {
    matches!(
        c,
        '\u{b7}' | '\u{387}' | '\u{1369}'
            ..='\u{1371}' | '\u{19da}' | '\u{2118}' | '\u{212e}' | '\u{30fb}' | '\u{ff65}'
    )
}

fn is_identifier_start(c: char) -> bool {
    unicode_ident::is_xid_start(c) && !is_symbol_or_digit(c)
        || is_compatibility_letter(c)
        || is_currency(c)
        || is_connector(c)
}

fn is_identifier_part(c: char) -> bool {
    unicode_ident::is_xid_continue(c) && !is_symbol_or_digit(c)
        || is_compatibility_letter(c)
        || is_currency(c)
}

struct Decoded {
    code: u32,
    end: usize,
}

struct Lexer<'s> {
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    lexed: Lexed,
}

type Lex<T> = Result<T, SyntaxError>;

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
#[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
pub fn lex(source: &str) -> Lex<Lexed> {
    if u32::try_from(source.len()).is_err() {
        return Err(SyntaxError {
            offset: 0,
            message: "the file is too large".to_owned(),
        });
    }
    let mut lexer = Lexer {
        source,
        bytes: source.as_bytes(),
        at: 0,
        lexed: Lexed {
            tokens: Vec::with_capacity(source.len() / 6 + 1),
            comments: Vec::new(),
        },
    };
    while lexer.next()? {}
    Ok(lexer.lexed)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lex refuses sources that do not fit in u32"
)]
const fn offset(at: usize) -> u32 {
    at as u32
}

fn error<T>(at: usize, message: &str) -> Lex<T> {
    Err(SyntaxError {
        offset: offset(at),
        message: message.to_owned(),
    })
}

impl Lexer<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.bytes.get(at).copied().unwrap_or(0)
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        self.lexed.tokens.push(Token {
            kind,
            start: offset(start),
            end: offset(self.at),
        });
    }

    fn operator(&mut self, kind: TokenKind, length: usize) {
        let start = self.at;
        self.at += length;
        self.push(kind, start);
    }

    fn next(&mut self) -> Lex<bool> {
        while class(self.byte(self.at)) & SPACE != 0 {
            self.at += 1;
        }
        let start = self.at;
        let Some(&first) = self.bytes.get(start) else {
            self.push(TokenKind::Eof, start);
            return Ok(false);
        };
        if class(first) & START != 0 {
            self.identifier()?;
            return Ok(true);
        }
        match first {
            b'(' => self.operator(TokenKind::LeftParen, 1),
            b')' => self.operator(TokenKind::RightParen, 1),
            b'{' => self.operator(TokenKind::LeftBrace, 1),
            b'}' => self.operator(TokenKind::RightBrace, 1),
            b'[' => self.operator(TokenKind::LeftBracket, 1),
            b']' => self.operator(TokenKind::RightBracket, 1),
            b';' => self.operator(TokenKind::Semicolon, 1),
            b',' => self.operator(TokenKind::Comma, 1),
            b'@' => self.operator(TokenKind::At, 1),
            b'.' => self.dot()?,
            b'0'..=b'9' => self.number()?,
            b'"' => self.string()?,
            b'\'' => self.character()?,
            b'/' if self.byte(start + 1) == b'/' => self.line_comment()?,
            b'/' if self.byte(start + 1) == b'*' => self.block_comment()?,
            b'\\' if self.byte(start + 1) == b'u' => return error(start, ESCAPE_OUTSIDE_LITERAL),
            _ => self.other(first)?,
        }
        Ok(true)
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn other(&mut self, first: u8) -> Lex<()> {
        let second = self.byte(self.at + 1);
        let third = self.byte(self.at + 2);
        let length = match (first, second) {
            (b':', b':') => {
                self.operator(TokenKind::DoubleColon, 2);
                return Ok(());
            }
            (b'-', b'>') => {
                self.operator(TokenKind::Arrow, 2);
                return Ok(());
            }
            (b'<', b'<') => 2 + usize::from(third == b'='),
            (b'>', b'>') if third == b'>' => 3 + usize::from(self.byte(self.at + 3) == b'='),
            (b'>', b'>') => 2 + usize::from(third == b'='),
            (
                b'=' | b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^',
                b'=',
            )
            | (b'&', b'&')
            | (b'|', b'|')
            | (b'+', b'+')
            | (b'-', b'-') => 2,
            (b'=', _) => {
                self.operator(TokenKind::Assign, 1);
                return Ok(());
            }
            (
                b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'~'
                | b'?' | b':',
                _,
            ) => 1,
            _ => return self.unusual(),
        };
        self.operator(TokenKind::Operator, length);
        Ok(())
    }

    fn unusual(&mut self) -> Lex<()> {
        let next = self.source.get(self.at..).and_then(|s| s.chars().next());
        if next.is_some_and(is_identifier_start) {
            return self.identifier();
        }
        let shown = next.unwrap_or('\u{fffd}').escape_default().to_string();
        error(self.at, &format!("illegal character '{shown}'"))
    }

    fn identifier(&mut self) -> Lex<()> {
        let start = self.at;
        loop {
            while class(self.byte(self.at)) & PART != 0 && self.at < self.bytes.len() {
                self.at += 1;
            }
            let stopped = self.byte(self.at);
            if stopped == b'\\' && self.byte(self.at + 1) == b'u' {
                return error(self.at, ESCAPE_OUTSIDE_LITERAL);
            }
            if stopped < 0x80 && !stopped.is_ascii_control() {
                break;
            }
            match self.source.get(self.at..).and_then(|s| s.chars().next()) {
                Some(c) if is_ignorable(c) => {
                    return error(self.at, "invisible characters in names are not supported");
                }
                Some(c) if is_identifier_part(c) => self.at += c.len_utf8(),
                _ => break,
            }
        }
        let text = self.source.get(start..self.at).unwrap_or("");
        let kind = match text {
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "null" => TokenKind::Null,
            "_" => TokenKind::Underscore,
            _ if matches!(text.len(), 2..=12) => {
                Keyword::parse(text).map_or(TokenKind::Identifier, TokenKind::Keyword)
            }
            _ => TokenKind::Identifier,
        };
        self.push(kind, start);
        Ok(())
    }

    fn dot(&mut self) -> Lex<()> {
        if self.byte(self.at + 1).is_ascii_digit() {
            return self.number();
        }
        if self.byte(self.at + 1) == b'.' && self.byte(self.at + 2) == b'.' {
            self.operator(TokenKind::Ellipsis, 3);
        } else {
            self.operator(TokenKind::Dot, 1);
        }
        Ok(())
    }

    fn number(&mut self) -> Lex<()> {
        let start = self.at;
        let (kind, end) = number::scan(self.bytes, start).map_err(|failure| SyntaxError {
            offset: offset(failure.at),
            message: failure.message.to_owned(),
        })?;
        self.at = end;
        if self.byte(end) == b'\\' && self.byte(end + 1) == b'u' {
            return error(end, ESCAPE_OUTSIDE_LITERAL);
        }
        self.push(kind, start);
        Ok(())
    }

    fn line_end(&self, from: usize) -> usize {
        self.bytes
            .get(from..)
            .and_then(|rest| rest.iter().position(|&b| b == b'\n' || b == b'\r'))
            .map_or(self.bytes.len(), |length| from + length)
    }

    fn line_comment(&mut self) -> Lex<()> {
        let start = self.at;
        let markdown = self.byte(start + 2) == b'/';
        let mut end = self.line_end(start);
        self.check_line_escapes(start, end)?;
        while let Some(next) = self.next_markdown_line(end)
            && markdown
        {
            end = self.line_end(next);
            self.check_line_escapes(next, end)?;
        }
        self.comment(start, end);
        Ok(())
    }

    fn next_markdown_line(&self, end: usize) -> Option<usize> {
        let mut next = end;
        if self.byte(next) == b'\r' {
            next += 1;
        }
        if self.byte(next) == b'\n' {
            next += 1;
        }
        while matches!(self.byte(next), b' ' | b'\t' | 0x0c) {
            next += 1;
        }
        (self.bytes.get(next..next + 3) == Some(b"///")).then_some(next)
    }

    fn comment(&mut self, start: usize, end: usize) {
        self.at = end;
        self.lexed.comments.push(Comment {
            start: offset(start),
            end: offset(end),
        });
    }

    fn check_line_escapes(&self, start: usize, end: usize) -> Lex<()> {
        let mut at = start;
        while let Some(length) = self
            .bytes
            .get(at..end)
            .and_then(|rest| rest.iter().position(|&b| b == b'\\'))
        {
            at += length;
            let decoded = self.decode(at)?;
            if decoded.end > at + 1 && (decoded.code == 0x0a || decoded.code == 0x0d) {
                return error(at, ESCAPE_OUTSIDE_LITERAL);
            }
            at = decoded.end;
        }
        Ok(())
    }

    fn block_comment(&mut self) -> Lex<()> {
        let start = self.at;
        let mut at = start + 2;
        loop {
            let Some(&byte) = self.bytes.get(at) else {
                return error(start, "unclosed comment");
            };
            match byte {
                b'*' if self.byte(at + 1) == b'/' => {
                    self.comment(start, at + 2);
                    return Ok(());
                }
                b'*' if self.byte(at + 1) == b'\\' => {
                    let next = self.decode(at + 1)?;
                    if next.code == u32::from(b'/') {
                        self.comment(start, next.end);
                        return Ok(());
                    }
                    at += 1;
                }
                b'\\' => {
                    let decoded = self.decode(at)?;
                    at = decoded.end;
                    if decoded.code == u32::from(b'*') {
                        let next = self.decode(at)?;
                        if next.code == u32::from(b'/') {
                            self.comment(start, next.end);
                            return Ok(());
                        }
                    }
                }
                _ => at += 1,
            }
        }
    }

    fn escape_is_eligible(&self, at: usize) -> bool {
        let before = self.bytes.get(..at).unwrap_or(&[]);
        before.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 0
    }

    fn decode(&self, at: usize) -> Lex<Decoded> {
        let byte = self.byte(at);
        if byte == b'\\' && self.byte(at + 1) == b'u' && self.escape_is_eligible(at) {
            let mut digits = at + 1;
            while self.byte(digits) == b'u' {
                digits += 1;
            }
            let mut code = 0;
            for index in digits..digits + 4 {
                let Some(digit) = char::from(self.byte(index)).to_digit(16) else {
                    return error(at, "illegal unicode escape");
                };
                code = code * 16 + digit;
            }
            return Ok(Decoded {
                code,
                end: digits + 4,
            });
        }
        if byte < 0x80 {
            return Ok(Decoded {
                code: u32::from(byte),
                end: at + 1,
            });
        }
        let c = self.source.get(at..).and_then(|s| s.chars().next());
        Ok(Decoded {
            code: c.map_or(0, u32::from),
            end: at + c.map_or(1, char::len_utf8),
        })
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn escape_sequence(&self, backslash: usize, after: usize, text_block: bool) -> Lex<usize> {
        let decoded = self.decode(after)?;
        let end = match u8::try_from(decoded.code).unwrap_or(0) {
            b'b' | b't' | b'n' | b'f' | b'r' | b's' | b'\'' | b'"' | b'\\' => decoded.end,
            first @ b'0'..=b'7' => {
                let mut end = decoded.end;
                let extra = if first <= b'3' { 2 } else { 1 };
                for _ in 0..extra {
                    let next = self.decode(end)?;
                    if !(u32::from(b'0')..=u32::from(b'7')).contains(&next.code) {
                        break;
                    }
                    end = next.end;
                }
                end
            }
            b'\n' if text_block => decoded.end,
            b'\r' if text_block && self.byte(decoded.end) == b'\n' => decoded.end + 1,
            b'\r' if text_block => decoded.end,
            _ => return error(backslash, "illegal escape character"),
        };
        Ok(end)
    }

    fn character(&mut self) -> Lex<()> {
        let start = self.at;
        if start + 1 >= self.bytes.len() {
            return error(start, "unclosed character literal");
        }
        let first = self.decode(start + 1)?;
        let end = match first.code {
            0x27 => return error(start, "empty character literal"),
            0x0a | 0x0d => return error(start, "illegal line end in character literal"),
            0x5c => self.escape_sequence(start + 1, first.end, false)?,
            0x1_0000.. => return error(start, "illegal character literal"),
            _ => first.end,
        };
        let close = self.decode(end)?;
        if close.code != u32::from(b'\'') {
            return error(start, "unclosed character literal");
        }
        self.at = close.end;
        self.push(TokenKind::CharLiteral, start);
        Ok(())
    }

    fn string(&mut self) -> Lex<()> {
        let start = self.at;
        if self.bytes.get(start..start + 3) == Some(b"\"\"\"") {
            return self.text_block();
        }
        let mut at = start + 1;
        loop {
            let Some(&byte) = self.bytes.get(at) else {
                return error(start, "unclosed string literal");
            };
            match byte {
                b'"' => {
                    at += 1;
                    break;
                }
                b'\n' | b'\r' => return error(start, "unclosed string literal"),
                b'\\' => {
                    let decoded = self.decode(at)?;
                    match decoded.code {
                        0x5c => at = self.escape_sequence(at, decoded.end, false)?,
                        0x0a | 0x0d => return error(start, "unclosed string literal"),
                        0x22 => {
                            at = decoded.end;
                            break;
                        }
                        _ => at = decoded.end,
                    }
                }
                _ => at += 1,
            }
        }
        self.at = at;
        self.push(TokenKind::StringLiteral, start);
        Ok(())
    }

    fn text_block(&mut self) -> Lex<()> {
        let start = self.at;
        let mut at = start + 3;
        let mut opening = self.decode(at)?;
        while matches!(opening.code, 0x20 | 0x09 | 0x0c) {
            at = opening.end;
            opening = self.decode(at)?;
        }
        if !matches!(opening.code, 0x0a | 0x0d) {
            return error(
                at,
                "illegal text block open delimiter, missing line terminator",
            );
        }
        let mut quotes = 0;
        while quotes < 3 {
            if at >= self.bytes.len() {
                return error(start, "unclosed text block");
            }
            let decoded = self.decode(at)?;
            quotes = if decoded.code == u32::from(b'"') {
                quotes + 1
            } else {
                0
            };
            at = if decoded.code == u32::from(b'\\') {
                self.escape_sequence(at, decoded.end, true)?
            } else {
                decoded.end
            };
        }
        self.at = at;
        self.push(TokenKind::TextBlock, start);
        Ok(())
    }
}
