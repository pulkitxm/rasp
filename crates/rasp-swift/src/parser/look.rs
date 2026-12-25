use super::spec::{SpecSet, TokenSpec};
use crate::arena::Arena;
use crate::lexer::{Cursor, Lexeme, Lexemes, StateTransition};
use crate::syntax::TokenKind;

#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub lexemes: Lexemes<'a>,
    pub current: Lexeme<'a>,
    pub tokens_consumed: usize,
    pub recursion: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LoopProgress<'a> {
    previous: Option<Cursor<'a>>,
}

impl<'a> Look<'a> {
    pub fn new(arena: &'a Arena, source: &'a str) -> Self {
        let mut lexemes = Lexemes::new(arena, source);
        let current = lexemes.advance();
        Self {
            lexemes,
            current,
            tokens_consumed: 0,
            recursion: 0,
        }
    }

    pub const fn lookahead(&self) -> Self {
        Self {
            tokens_consumed: 0,
            ..*self
        }
    }

    pub const fn peek(&self) -> &Lexeme<'a> {
        self.lexemes.peek()
    }

    pub const fn at_start_of_line(&self) -> bool {
        self.current.is_at_start_of_line
    }

    pub fn at(&self, set: impl SpecSet) -> bool {
        set.find(&self.current).is_some()
    }

    pub fn peek_at(&self, set: impl SpecSet) -> bool {
        set.find(self.peek()).is_some()
    }

    pub fn at_prefix(&self, prefix: &str) -> bool {
        self.current.text().starts_with(prefix)
    }

    pub fn at_contextual_punctuator(&self, name: &str) -> bool {
        is_contextual_punctuator(&self.current, name)
    }

    pub fn has_progressed(&self, progress: &mut LoopProgress<'a>) -> bool {
        progress
            .previous
            .replace(self.current.cursor)
            .is_none_or(|previous| self.current.cursor.has_progressed(&previous))
    }

    pub fn skip_token(&mut self) {
        self.tokens_consumed += 1;
        self.current = self.lexemes.advance();
    }

    pub fn skip_if(&mut self, set: impl SpecSet) -> bool {
        let found = self.at(set);
        if found {
            self.skip_token();
        }
        found
    }

    pub fn skip_if_followed_by(&mut self, first: impl SpecSet, second: impl SpecSet) -> bool {
        let found = self.at(first) && self.peek_at(second);
        if found {
            self.skip_token();
            self.skip_token();
        }
        found
    }

    pub fn skip_prefix(&mut self, prefix: &str) {
        if self.current.text() == prefix {
            self.skip_token();
            return;
        }
        let consumed = self.current.leading_len + prefix.len();
        self.lexemes.advance_by(consumed, &mut self.current);
    }

    pub fn skip_if_prefix(&mut self, prefix: &str) -> bool {
        let found = self.at_prefix(prefix);
        if found {
            self.skip_prefix(prefix);
        }
        found
    }

    pub fn perform(&mut self, transition: StateTransition<'a>) {
        self.lexemes.perform(transition, &mut self.current);
    }

    pub fn find(&self, set: impl SpecSet) -> Option<TokenSpec> {
        set.find(&self.current)
    }
}

pub fn is_contextual_punctuator(lexeme: &Lexeme<'_>, name: &str) -> bool {
    matches!(
        lexeme.kind,
        TokenKind::BinaryOperator | TokenKind::PrefixOperator | TokenKind::PostfixOperator
    ) && lexeme.text() == name
}
