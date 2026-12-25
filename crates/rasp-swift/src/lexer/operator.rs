use super::cursor::{Cursor, LexResult};
use super::diagnostic::DiagnosticKind;
use super::state::{State, StateTransition};
use super::unicode::is_operator_continuation;
use crate::syntax::{Keyword, TokenKind};

impl<'a> Cursor<'a> {
    pub(super) fn is_left_bound(&self) -> bool {
        if self.position == 0 {
            return false;
        }
        let byte_before_previous = || {
            self.position
                .checked_sub(2)
                .and_then(|index| self.bytes().get(index).copied())
        };
        match self.previous() {
            b' ' | b'\r' | b'\n' | b'\t' | b'(' | b'[' | b'{' | b',' | b';' | b':' | 0 => false,
            b'/' => byte_before_previous() != Some(b'*'),
            0xA0 => byte_before_previous() != Some(0xC2),
            _ => true,
        }
    }

    pub(super) fn is_right_bound(&self, is_left_bound: bool) -> bool {
        match self.peek() {
            None
            | Some(b' ' | b'\r' | b'\n' | b'\t' | b')' | b']' | b'}' | b',' | b';' | b':' | 0) => {
                false
            }
            Some(b'.') => !is_left_bound,
            Some(b'/') => !matches!(self.peek_at(1), Some(b'/' | b'*')),
            Some(0xC2) => !self.is_at(1, 0xA0),
            Some(_) => true,
        }
    }

    pub(super) fn lex_postfix_optional_chain(&mut self) -> Option<LexResult<'a>> {
        if !self.is_left_bound() {
            return None;
        }
        let kind = if self.is_at(0, b'!') {
            TokenKind::ExclamationMark
        } else {
            TokenKind::PostfixQuestionMark
        };
        let result = self.lex_punctuation(kind);
        if self.previous_keyword == Some(Keyword::Try) {
            let state = State::PreferRegexOverBinaryOperator;
            return Some(result.with_transition(StateTransition::Push(state)));
        }
        Some(result)
    }

    pub(super) fn classify_operator_token(start: &Self, end: &Self) -> LexResult<'a> {
        let left_bound = start.is_left_bound();
        let right_bound = end.is_right_bound(left_bound);
        let text = end.text_from(start.position);
        match text {
            "=" if left_bound != right_bound => {
                return LexResult::failing(
                    TokenKind::Equal,
                    DiagnosticKind::EqualMustHaveConsistentWhitespaceOnBothSides,
                    start.position + usize::from(right_bound),
                );
            }
            "=" => return LexResult::new(TokenKind::Equal),
            "&" if right_bound && !left_bound => {
                return LexResult::new(TokenKind::PrefixAmpersand);
            }
            "." => return LexResult::new(TokenKind::Period),
            "?" if left_bound => return LexResult::new(TokenKind::PostfixQuestionMark),
            "?" => return LexResult::new(TokenKind::InfixQuestionMark),
            "->" => return LexResult::new(TokenKind::Arrow),
            _ if text.contains("*/") => {
                return LexResult::failing(
                    TokenKind::Unknown,
                    DiagnosticKind::UnexpectedBlockCommentEnd,
                    start.position,
                );
            }
            _ => {}
        }
        LexResult::new(match (left_bound, right_bound) {
            (true, false) => TokenKind::PostfixOperator,
            (false, true) => TokenKind::PrefixOperator,
            _ => TokenKind::BinaryOperator,
        })
    }

    pub(super) fn lex_operator_identifier(
        &mut self,
        prefer_regex_over_binary_operator: bool,
    ) -> LexResult<'a> {
        let start = *self;
        self.advance_over_operator();
        let text = self.text_from(start.position);
        if let Some(slash) = text.find('/') {
            let regex = self.try_lex_operator_as_regex_literal(
                &start,
                start.position + slash,
                prefer_regex_over_binary_operator,
            );
            if let Some(result) = regex {
                return result;
            }
            if let Some(comment) = find_comment_start(text) {
                self.position = start.position + comment;
            }
        }
        Self::classify_operator_token(&start, self)
    }

    fn advance_over_operator(&mut self) {
        let starts_with_period = self.is_at(0, b'.');
        self.advance_scalar();
        while (starts_with_period || !self.is_at(0, b'.'))
            && !self.is_at_editor_placeholder()
            && self.advance_if(is_operator_continuation)
        {}
    }

    fn is_at_editor_placeholder(&self) -> bool {
        if !self.starts_with("<#") {
            return false;
        }
        let mut end = *self;
        loop {
            end.advance_until_byte(|byte| byte == b'\n' || byte == b'#');
            if !end.advance_matching(b'#') {
                return false;
            }
            if end.is_at(0, b'>') {
                return true;
            }
        }
    }
}

fn find_comment_start(operator: &str) -> Option<usize> {
    let pairs = operator.as_bytes().windows(2);
    pairs
        .skip(1)
        .position(|pair| matches!(pair, b"//" | b"/*"))
        .map(|index| index + 1)
}
