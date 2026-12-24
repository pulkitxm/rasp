mod cursor;
mod diagnostic;
mod identifier;
mod number;
mod operator;
mod regex;
mod state;
mod string;
#[cfg(test)]
mod tests;
mod trivia;
mod unicode;

pub use cursor::Cursor;
pub use regex::RegexLiteralLexemes;
pub use state::{State, StateTransition, StringLiteralKind};
pub use trivia::parse_trivia;

use crate::arena::Arena;
use crate::syntax::{Keyword, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LexerErrorKind<'a> {
    EditorPlaceholder,
    Other(&'a str),
    Warning(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexerError<'a> {
    pub kind: LexerErrorKind<'a>,
    pub byte_offset: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Lexeme<'a> {
    pub kind: TokenKind,
    pub keyword: Option<Keyword>,
    pub is_at_start_of_line: bool,
    pub error: Option<LexerError<'a>>,
    pub source: &'a str,
    pub start: usize,
    pub leading_len: usize,
    pub text_len: usize,
    pub trailing_len: usize,
    pub cursor: Cursor<'a>,
}

impl<'a> Lexeme<'a> {
    pub const fn byte_len(&self) -> usize {
        self.leading_len + self.text_len + self.trailing_len
    }

    pub fn text(&self) -> &'a str {
        self.part(self.start + self.leading_len, self.text_len)
    }

    pub fn leading_text(&self) -> &'a str {
        self.part(self.start, self.leading_len)
    }

    pub fn trailing_text(&self) -> &'a str {
        self.part(
            self.start + self.leading_len + self.text_len,
            self.trailing_len,
        )
    }

    fn part(&self, start: usize, length: usize) -> &'a str {
        self.source.get(start..start + length).unwrap_or_default()
    }

    pub fn is_lexer_classified_keyword(&self) -> bool {
        self.kind == TokenKind::Keyword && self.keyword.is_some_and(Keyword::is_lexer_classified)
    }

    pub fn is_editor_placeholder(&self) -> bool {
        self.kind == TokenKind::Identifier
            && self.text().starts_with("<#")
            && self.text().ends_with("#>")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lexemes<'a> {
    arena: &'a Arena,
    cursor: Cursor<'a>,
    next: Lexeme<'a>,
}

impl<'a> Lexemes<'a> {
    pub fn new(arena: &'a Arena, source: &'a str) -> Self {
        let mut cursor = Cursor::new(source);
        let next = cursor.next_token(arena);
        Self {
            arena,
            cursor,
            next,
        }
    }

    pub fn advance(&mut self) -> Lexeme<'a> {
        let current = self.next;
        self.next = self.cursor.next_token(self.arena);
        current
    }

    pub const fn peek(&self) -> &Lexeme<'a> {
        &self.next
    }

    pub fn advance_by(&mut self, offset: usize, current: &mut Lexeme<'a>) {
        self.cursor = current.cursor;
        self.cursor.skip_bytes(offset);
        self.next = self.cursor.next_token(self.arena);
        *current = self.advance();
    }

    pub fn perform(&mut self, transition: StateTransition<'a>, current: &mut Lexeme<'a>) {
        self.cursor = current.cursor;
        self.cursor.perform(transition, self.arena);
        self.next = self.cursor.next_token(self.arena);
        *current = self.advance();
    }
}
