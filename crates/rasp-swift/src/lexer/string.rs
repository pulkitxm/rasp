use super::cursor::{Cursor, LexResult, TriviaLexingMode};
use super::diagnostic::{DiagnosticKind, LexingDiagnostic};
use super::state::{State, StateTransition, StringLiteralKind};
use super::unicode::{is_digit, is_hex_digit, is_letter, is_unprintable_ascii};
use crate::syntax::TokenKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CharacterLex {
    Success(char),
    ValidatedEscapeSequence(char),
    EndOfString,
    Error(DiagnosticKind),
}

const fn needs_attention_in_string_literal(byte: u8) -> bool {
    byte < b' ' || byte == b'"' || byte == b'\'' || byte == b'\\' || byte == 0x7F
}

impl<'a> Cursor<'a> {
    pub(super) fn lex_after_raw_string_delimiter(
        &mut self,
        delimiter_length: usize,
    ) -> LexResult<'a> {
        match self.peek() {
            Some(b'\'' | b'"') => self.lex_string_quote(None, delimiter_length),
            None => LexResult::new(TokenKind::EndOfFile),
            Some(_) => unreachable!("a raw string delimiter is followed by a quote"),
        }
    }

    pub(super) fn lex_after_string_literal(&mut self, kind: StringLiteralKind) -> LexResult<'a> {
        match self.peek() {
            Some(b'\'' | b'"') => self.lex_string_quote(Some(kind), 0),
            None => LexResult::new(TokenKind::EndOfFile),
            Some(_) => unreachable!("the contents of a string literal are followed by a quote"),
        }
    }

    pub(super) fn lex_after_closing_string_quote(&mut self) -> LexResult<'a> {
        match self.peek() {
            Some(b'#') => {
                self.advance_while_byte(|byte| byte == b'#');
                LexResult::new(TokenKind::RawStringPoundDelimiter)
                    .with_transition(StateTransition::Pop)
            }
            None => LexResult::new(TokenKind::EndOfFile),
            Some(_) => unreachable!("the closing quote of a raw string is followed by a pound"),
        }
    }

    pub(super) fn lex_in_string_interpolation_start(
        &mut self,
        kind: StringLiteralKind,
    ) -> LexResult<'a> {
        match self.peek() {
            Some(b'\\') => self.lex_punctuation(TokenKind::Backslash),
            Some(b'#') => {
                self.advance_while_byte(|byte| byte == b'#');
                LexResult::new(TokenKind::RawStringPoundDelimiter)
            }
            Some(b'(') => {
                let paren_count = 0;
                self.lex_punctuation(TokenKind::LeftParen).with_transition(
                    StateTransition::Replace(State::InStringInterpolation { kind, paren_count }),
                )
            }
            None => LexResult::new(TokenKind::EndOfFile),
            Some(_) => unreachable!("an interpolation starts with a backslash, pounds and a paren"),
        }
    }

    pub(super) fn lex_in_string_interpolation(
        &mut self,
        kind: StringLiteralKind,
        paren_count: usize,
    ) -> LexResult<'a> {
        let counting = |paren_count| {
            StateTransition::Replace(State::InStringInterpolation { kind, paren_count })
        };
        match self.peek() {
            Some(b'(') => self
                .lex_punctuation(TokenKind::LeftParen)
                .with_transition(counting(paren_count + 1)),
            Some(b')') => {
                self.lex_punctuation(TokenKind::RightParen)
                    .with_transition(match paren_count {
                        0 => StateTransition::Pop,
                        _ => counting(paren_count - 1),
                    })
            }
            Some(b'\r' | b'\n') => {
                LexResult::new(TokenKind::StringSegment).with_transition(StateTransition::Pop)
            }
            _ => self.lex_normal(false),
        }
    }

    pub(super) fn advance_if_opening_raw_string_delimiter(&mut self) -> Option<usize> {
        let mut end = *self;
        end.advance_while_byte(|byte| byte == b'#');
        if end.peek() != Some(b'"') {
            return None;
        }
        let length = end.position - self.position;
        self.position = end.position;
        Some(length)
    }

    fn state_transition_after_lexing_string_quote(
        &self,
        kind: StringLiteralKind,
    ) -> StateTransition<'a> {
        match self.current_state() {
            State::AfterStringLiteral {
                is_raw_string: true,
                ..
            } => StateTransition::Replace(State::AfterClosingStringQuote),
            State::AfterStringLiteral {
                is_raw_string: false,
                ..
            } => StateTransition::Pop,
            State::AfterRawStringDelimiter { delimiter_length } => {
                StateTransition::Replace(State::InStringLiteral {
                    kind,
                    delimiter_length,
                })
            }
            _ => StateTransition::Push(State::InStringLiteral {
                kind,
                delimiter_length: 0,
            }),
        }
    }

    pub(super) fn lex_string_quote(
        &mut self,
        matching_opening: Option<StringLiteralKind>,
        leading_delimiter_length: usize,
    ) -> LexResult<'a> {
        let quote = |cursor: &Self, token, kind| {
            LexResult::new(token)
                .with_transition(cursor.state_transition_after_lexing_string_quote(kind))
        };
        if self.advance_matching(b'\'') {
            return quote(self, TokenKind::SingleQuote, StringLiteralKind::SingleQuote);
        }
        let mut multiline_end = *self;
        multiline_end.position += 3;
        self.position += 1;
        if matching_opening == Some(StringLiteralKind::SingleLine)
            || !(self.is_at(0, b'"') && self.is_at(1, b'"'))
            || (leading_delimiter_length > 0
                && multiline_end.is_single_line_raw_string(leading_delimiter_length))
        {
            return quote(self, TokenKind::StringQuote, StringLiteralKind::SingleLine);
        }

        self.position = multiline_end.position;
        let mut result = quote(
            self,
            TokenKind::MultilineStringQuote,
            StringLiteralKind::MultiLine,
        );
        if matching_opening.is_none() && self.is_at_newline() {
            result.trailing_trivia_lexing_mode =
                Some(TriviaLexingMode::EscapedNewlineInMultiLineStringLiteral);
        }
        result
    }

    fn is_single_line_raw_string(mut self, delimiter_length: usize) -> bool {
        if self.advance_if_string_delimiter(delimiter_length) {
            return true;
        }
        loop {
            self.advance_until_byte(|byte| byte == b'"' || byte == b'\n' || byte == b'\r');
            if !self.advance_matching(b'"') {
                return false;
            }
            if self.advance_if_string_delimiter(delimiter_length) {
                return true;
            }
        }
    }

    fn is_at_string_interpolation_anchor(mut self, delimiter_length: usize) -> bool {
        self.advance_matching(b'\\')
            && self.advance_if_string_delimiter(delimiter_length)
            && self.is_at(0, b'(')
    }

    fn is_at_escaped_newline(mut self, delimiter_length: usize) -> bool {
        if !self.advance_matching(b'\\') || !self.advance_if_string_delimiter(delimiter_length) {
            return false;
        }
        self.advance_while_byte(|byte| byte == b' ' || byte == b'\t');
        self.is_at_newline()
    }

    pub(super) fn lex_in_string_literal(
        &mut self,
        kind: StringLiteralKind,
        delimiter_length: usize,
    ) -> LexResult<'a> {
        if self.is_at_end_of_file() {
            return LexResult::new(TokenKind::EndOfFile);
        }
        let segment = LexResult::new(TokenKind::StringSegment);
        let end_of_contents = StateTransition::Replace(State::AfterStringLiteral {
            kind,
            is_raw_string: delimiter_length > 0,
        });
        let mut error = None;
        loop {
            self.advance_until_byte(needs_attention_in_string_literal);
            match self.peek() {
                Some(b'\\') => {
                    if self.is_at_string_interpolation_anchor(delimiter_length) {
                        return segment
                            .with_error(error)
                            .with_transition(StateTransition::Push(
                                State::InStringInterpolationStart { kind },
                            ));
                    }
                    if kind == StringLiteralKind::MultiLine
                        && self.is_at_escaped_newline(delimiter_length)
                    {
                        return LexResult {
                            trailing_trivia_lexing_mode: Some(
                                TriviaLexingMode::EscapedNewlineInMultiLineStringLiteral,
                            ),
                            ..segment
                        };
                    }
                }
                Some(b'\r' | b'\n') if kind == StringLiteralKind::MultiLine => {
                    if !self.advance_matching(b'\r') || self.is_at(0, b'\n') {
                        self.position += 1;
                    }
                    return LexResult {
                        ends_with_newline: true,
                        ..segment.with_error(error)
                    };
                }
                Some(b'\r' | b'\n') => {
                    return segment
                        .with_error(error)
                        .with_transition(StateTransition::Pop);
                }
                None => {
                    return segment.with_error(error).with_transition(end_of_contents);
                }
                Some(_) => {}
            }

            let start = self.position;
            match self.lex_character_in_string_literal(kind, delimiter_length) {
                CharacterLex::Success(_) => {}
                CharacterLex::ValidatedEscapeSequence(escaped) => {
                    if escaped == '\n' || escaped == '\r' {
                        return segment.with_error(error);
                    }
                }
                CharacterLex::Error(kind) => {
                    error = error.or(Some(LexingDiagnostic::new(kind, start)));
                }
                CharacterLex::EndOfString => {
                    self.position = start;
                    return segment.with_error(error).with_transition(end_of_contents);
                }
            }
        }
    }

    fn lex_character_in_string_literal(
        &mut self,
        kind: StringLiteralKind,
        delimiter_length: usize,
    ) -> CharacterLex {
        let Some(scalar) = self.advance_scalar() else {
            return CharacterLex::EndOfString;
        };
        match scalar {
            '"' if self.advance_if_closing_quote(kind, delimiter_length) => {
                CharacterLex::EndOfString
            }
            '\'' if kind == StringLiteralKind::SingleQuote => CharacterLex::EndOfString,
            '\0' => CharacterLex::Error(DiagnosticKind::NulCharacter),
            '\\' => {
                if self.advance_if_string_delimiter(delimiter_length) {
                    self.lex_escaped_character()
                } else {
                    CharacterLex::Success(scalar)
                }
            }
            '\t' if kind == StringLiteralKind::MultiLine => CharacterLex::Success(scalar),
            _ if is_unprintable_ascii(scalar) => {
                CharacterLex::Error(DiagnosticKind::UnprintableAsciiCharacter)
            }
            _ => CharacterLex::Success(scalar),
        }
    }

    fn advance_if_closing_quote(
        &mut self,
        kind: StringLiteralKind,
        delimiter_length: usize,
    ) -> bool {
        let mut end = *self;
        let is_closing = match kind {
            StringLiteralKind::SingleLine => true,
            StringLiteralKind::MultiLine => {
                end.advance_matching(b'"') && end.advance_matching(b'"')
            }
            StringLiteralKind::SingleQuote => false,
        } && end.advance_if_string_delimiter(delimiter_length);
        if is_closing {
            self.position = end.position;
        }
        is_closing
    }

    fn lex_escaped_character(&mut self) -> CharacterLex {
        let escaped = match self.peek() {
            Some(b'0') => '\0',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'"') => '"',
            Some(b'\'') => '\'',
            Some(b'\\') => '\\',
            Some(b'u') => {
                self.position += 1;
                return self.lex_unicode_escape();
            }
            Some(byte) => {
                self.position += usize::from(is_digit(byte) || is_letter(byte));
                return CharacterLex::Error(DiagnosticKind::InvalidEscapeSequenceInStringLiteral);
            }
            None => {
                return CharacterLex::Error(DiagnosticKind::InvalidEscapeSequenceInStringLiteral);
            }
        };
        self.position += 1;
        CharacterLex::ValidatedEscapeSequence(escaped)
    }

    fn lex_unicode_escape(&mut self) -> CharacterLex {
        if !self.advance_matching(b'{') {
            return CharacterLex::Error(DiagnosticKind::ExpectedHexCodeInUnicodeEscape);
        }
        let digits_start = self.position;
        self.advance_while_byte(is_hex_digit);
        let digits = self.text_from(digits_start);
        if !self.advance_matching(b'}') {
            return CharacterLex::Error(DiagnosticKind::ExpectedClosingBraceInUnicodeEscape);
        }
        if !(1..=8).contains(&digits.len()) {
            return CharacterLex::Error(DiagnosticKind::InvalidNumberOfHexDigitsInUnicodeEscape);
        }
        u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
            .map_or(
                CharacterLex::Error(DiagnosticKind::InvalidEscapeSequenceInStringLiteral),
                CharacterLex::ValidatedEscapeSequence,
            )
    }

    fn advance_if_string_delimiter(&mut self, delimiter_length: usize) -> bool {
        if delimiter_length == 0 {
            return true;
        }
        let mut end = *self;
        end.advance_while_byte(|byte| byte == b'#');
        let pounds = end.position - self.position;
        if pounds < delimiter_length {
            return false;
        }
        self.position += pounds.min(delimiter_length + 1);
        true
    }

    pub(super) fn find_end_of_curly_quote_string_literal(mut self) -> Option<usize> {
        loop {
            if self.is_at_end_of_file()
                || self.is_at_newline()
                || (self.is_at(0, b'\\') && self.is_at(1, b'('))
            {
                return None;
            }
            match self.lex_character_in_string_literal(StringLiteralKind::SingleLine, 0) {
                CharacterLex::Error(_) => return None,
                CharacterLex::EndOfString | CharacterLex::Success('\u{201D}') => {
                    return Some(self.position);
                }
                _ => {}
            }
        }
    }
}
