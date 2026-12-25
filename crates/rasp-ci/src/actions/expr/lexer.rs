use super::ExprError;
use crate::actions::go::{quote_char, sub};
use crate::actions::scanner::{Position, Scanner};

const PUNCTUATION: &str =
    "''', '}', '(', ')', '[', ']', '.', '!', '<', '>', '=', '&', '|', '*', ',', ' '";
const DIGITS: &str = "'0'..'9'";
const LETTERS: &str = "'a'..'z', 'A'..'Z', '_'";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    End,
    Ident,
    String,
    Int,
    Float,
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Dot,
    Not,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Eq,
    NotEq,
    And,
    Or,
    Star,
    Comma,
}

impl TokenKind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::End => "END",
            Self::Ident => "IDENT",
            Self::String => "STRING",
            Self::Int => "INTEGER",
            Self::Float => "FLOAT",
            Self::LeftParen => "(",
            Self::RightParen => ")",
            Self::LeftBracket => "[",
            Self::RightBracket => "]",
            Self::Dot => ".",
            Self::Not => "!",
            Self::Less => "<",
            Self::LessEq => "<=",
            Self::Greater => ">",
            Self::GreaterEq => ">=",
            Self::Eq => "==",
            Self::NotEq => "!=",
            Self::And => "&&",
            Self::Or => "||",
            Self::Star => "*",
            Self::Comma => ",",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Token<'a> {
    pub(crate) kind: TokenKind,
    pub(crate) value: &'a str,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Debug)]
pub(crate) struct Lexer<'a> {
    scanner: Scanner<'a>,
    start: Position,
    pub(crate) error: Option<ExprError>,
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r' | '\t')
}

impl<'a> Lexer<'a> {
    pub(crate) const fn new(source: &'a str) -> Self {
        Self {
            scanner: Scanner::new(source),
            start: Position {
                offset: 0,
                line: 1,
                column: 1,
            },
            error: None,
        }
    }

    fn peek(&mut self) -> Option<char> {
        let next = self.scanner.peek();
        self.check_nul();
        next
    }

    fn skip(&mut self) {
        _ = self.scanner.next();
        self.check_nul();
    }

    fn check_nul(&mut self) {
        if let Some(position) = self.scanner.take_nul() {
            self.fail_at(
                position,
                "scan error while lexing expression: invalid character NUL".to_owned(),
            );
        }
    }

    fn eat(&mut self) -> Option<char> {
        self.skip();
        self.peek()
    }

    pub(crate) const fn offset(&self) -> usize {
        self.scanner.position().offset
    }

    fn fail_at(&mut self, position: Position, message: String) {
        if self.error.is_none() {
            self.error = Some(ExprError {
                message,
                line: position.line,
                column: position.column,
            });
        }
    }

    fn fail(&mut self, message: String) {
        self.fail_at(self.scanner.position(), message);
    }

    fn token(&mut self, kind: TokenKind) -> Token<'a> {
        let end = self.scanner.position();
        let start = std::mem::replace(&mut self.start, end);
        Token {
            kind,
            value: sub(self.scanner.source, start.offset, end.offset),
            line: start.line,
            column: start.column,
        }
    }

    const fn end(&self) -> Token<'a> {
        Token {
            kind: TokenKind::End,
            value: "",
            line: self.start.line,
            column: self.start.column,
        }
    }

    fn unexpected(&mut self, found: Option<char>, place: &str, expected: &str) -> Token<'a> {
        let what = found.map_or_else(
            || "EOF".to_owned(),
            |c| format!("character {}", quote_char(c)),
        );
        let note = if found == Some('"') {
            ". do you mean string literals? only single quotes are available for string delimiter"
        } else {
            ""
        };
        self.fail(format!(
            "got unexpected {what} while lexing {place}, expecting {expected}{note}"
        ));
        self.end()
    }

    fn eat_while(&mut self, accept: impl Fn(char) -> bool) -> Option<char> {
        loop {
            let next = self.eat();
            if !next.is_some_and(&accept) {
                return next;
            }
        }
    }

    fn pending(&self) -> &'a str {
        sub(self.scanner.source, self.start.offset, self.offset())
    }

    fn number(&mut self) -> Token<'a> {
        let mut next = self.peek();
        if next == Some('-') {
            next = self.eat();
        }
        if next == Some('0') {
            next = self.eat();
            if next == Some('x') {
                self.skip();
                return self.hex_number();
            }
        } else {
            if !next.is_some_and(|c| c.is_ascii_digit()) {
                return self.unexpected(next, "integer part of number", DIGITS);
            }
            next = self.eat_while(|c| c.is_ascii_digit());
        }
        let has_fraction = next == Some('.');
        if has_fraction {
            next = self.eat();
            if !next.is_some_and(|c| c.is_ascii_digit()) {
                return self.unexpected(next, "fraction part of float number", DIGITS);
            }
            next = self.eat_while(|c| c.is_ascii_digit());
        }
        let has_exponent = matches!(next, Some('e' | 'E'));
        if has_exponent {
            next = self.eat();
            if next == Some('-') {
                next = self.eat();
            }
            if next == Some('0') {
                next = self.eat();
            } else {
                if !next.is_some_and(|c| c.is_ascii_digit()) {
                    return self.unexpected(next, "exponent part of float number", DIGITS);
                }
                next = self.eat_while(|c| c.is_ascii_digit());
            }
        }
        if next.is_some_and(|c| c.is_ascii_alphanumeric()) {
            let place = format!("character following number {}", self.pending());
            return self.unexpected(next, &place, PUNCTUATION);
        }
        self.token(if has_fraction || has_exponent {
            TokenKind::Float
        } else {
            TokenKind::Int
        })
    }

    fn hex_number(&mut self) -> Token<'a> {
        let mut next = self.peek();
        if next == Some('0') {
            next = self.eat();
        } else {
            if !next.is_some_and(|c| c.is_ascii_hexdigit()) {
                let expected = format!("{DIGITS}, 'a'..'f', 'A'..'F'");
                return self.unexpected(next, "hex integer", &expected);
            }
            next = self.eat_while(|c| c.is_ascii_hexdigit());
        }
        if next.is_some_and(|c| c.is_ascii_alphanumeric()) {
            let place = format!("character following hex integer {}", self.pending());
            return self.unexpected(next, &place, PUNCTUATION);
        }
        self.token(TokenKind::Int)
    }

    fn string(&mut self) -> Token<'a> {
        loop {
            match self.eat() {
                Some('\'') => {
                    if self.eat() != Some('\'') {
                        return self.token(TokenKind::String);
                    }
                }
                None => return self.unexpected(None, "end of string literal", "'''"),
                Some(_) => {}
            }
        }
    }

    fn pair(&mut self, second: char, place: &str, expected: &str, kind: TokenKind) -> Token<'a> {
        let next = self.eat();
        if next != Some(second) {
            return self.unexpected(next, place, expected);
        }
        self.skip();
        self.token(kind)
    }

    fn optional_eq(&mut self, plain: TokenKind, with_eq: TokenKind) -> Token<'a> {
        if self.eat() == Some('=') {
            self.skip();
            return self.token(with_eq);
        }
        self.token(plain)
    }

    fn single(&mut self, kind: TokenKind) -> Token<'a> {
        self.skip();
        self.token(kind)
    }

    pub(crate) fn next_token(&mut self) -> Token<'a> {
        while self.peek().is_some_and(is_space) {
            self.skip();
            self.start = self.scanner.position();
        }
        let Some(next) = self.peek() else {
            self.fail("unexpected EOF while lexing expression".to_owned());
            return self.end();
        };
        match next {
            'a'..='z' | 'A'..='Z' | '_' => {
                _ = self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                self.token(TokenKind::Ident)
            }
            '0'..='9' | '-' => self.number(),
            '\'' => self.string(),
            '}' => self.pair('}', "end marker }}", "'}'", TokenKind::End),
            '!' => self.optional_eq(TokenKind::Not, TokenKind::NotEq),
            '<' => self.optional_eq(TokenKind::Less, TokenKind::LessEq),
            '>' => self.optional_eq(TokenKind::Greater, TokenKind::GreaterEq),
            '=' => self.pair('=', "== operator", "'='", TokenKind::Eq),
            '&' => self.pair('&', "&& operator", "'&'", TokenKind::And),
            '|' => self.pair('|', "|| operator", "'|'", TokenKind::Or),
            '(' => self.single(TokenKind::LeftParen),
            ')' => self.single(TokenKind::RightParen),
            '[' => self.single(TokenKind::LeftBracket),
            ']' => self.single(TokenKind::RightBracket),
            '.' => self.single(TokenKind::Dot),
            '*' => self.single(TokenKind::Star),
            ',' => self.single(TokenKind::Comma),
            _ => {
                let expected = format!("{LETTERS}, {DIGITS}, {PUNCTUATION}");
                self.unexpected(Some(next), "expression", &expected)
            }
        }
    }
}
