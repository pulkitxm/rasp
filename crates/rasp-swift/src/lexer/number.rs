use super::cursor::{Cursor, LexResult};
use super::diagnostic::{DiagnosticKind, LexingDiagnostic};
use super::unicode::{is_digit, is_hex_digit, is_valid_identifier_continuation};
use crate::syntax::TokenKind;

const fn is_decimal_or_underscore(byte: u8) -> bool {
    is_digit(byte) || byte == b'_'
}

const fn is_hex_or_underscore(byte: u8) -> bool {
    is_hex_digit(byte) || byte == b'_'
}

impl<'a> Cursor<'a> {
    pub(super) fn lex_number(&mut self) -> LexResult<'a> {
        if self.is_at(0, b'0') {
            match self.peek_at(1) {
                Some(b'x') => return self.lex_hex_number(),
                Some(b'o') => {
                    return self.lex_radix_number(
                        |byte| matches!(byte, b'0'..=b'7'),
                        DiagnosticKind::InvalidOctalDigitInIntegerLiteral,
                    );
                }
                Some(b'b') => {
                    return self.lex_radix_number(
                        |byte| matches!(byte, b'0' | b'1'),
                        DiagnosticKind::InvalidBinaryDigitInIntegerLiteral,
                    );
                }
                _ => {}
            }
        }
        self.advance_while_byte(is_decimal_or_underscore);
        match self.peek() {
            Some(b'.') => {
                if !self.peek_at(1).is_some_and(is_digit)
                    || self.previous_token_kind == Some(TokenKind::Period)
                {
                    return LexResult::new(TokenKind::IntegerLiteral);
                }
                self.position += 1;
                self.advance_while_byte(is_decimal_or_underscore);
            }
            Some(b'e' | b'E') => {}
            _ => {
                return self.finish_number(
                    TokenKind::IntegerLiteral,
                    DiagnosticKind::InvalidDecimalDigitInIntegerLiteral,
                );
            }
        }
        if !self.advance_matching(b'e') && !self.advance_matching(b'E') {
            return LexResult::new(TokenKind::FloatLiteral);
        }
        self.advance_over_sign();
        if !self.peek().is_some_and(is_digit) {
            return self.lex_invalid_exponent();
        }
        self.lex_exponent_digits()
    }

    fn lex_radix_number(
        &mut self,
        is_radix_digit: impl Fn(u8) -> bool,
        error: DiagnosticKind,
    ) -> LexResult<'a> {
        self.position += 2;
        if self.peek().is_some_and(|byte| !is_radix_digit(byte)) {
            let start = self.position;
            self.advance_while(is_valid_identifier_continuation);
            return LexResult::failing(TokenKind::IntegerLiteral, error, start);
        }
        self.advance_while_byte(|byte| is_radix_digit(byte) || byte == b'_');
        self.finish_number(TokenKind::IntegerLiteral, error)
    }

    fn finish_number(&mut self, kind: TokenKind, error: DiagnosticKind) -> LexResult<'a> {
        let start = self.position;
        self.advance_while(is_valid_identifier_continuation);
        if self.position > start {
            return LexResult::failing(kind, error, start);
        }
        LexResult::new(kind)
    }

    fn advance_over_sign(&mut self) -> bool {
        self.advance_matching(b'-') || self.advance_matching(b'+')
    }

    fn lex_exponent_digits(&mut self) -> LexResult<'a> {
        self.advance_while_byte(is_decimal_or_underscore);
        self.finish_number(
            TokenKind::FloatLiteral,
            DiagnosticKind::InvalidFloatingPointExponentDigit,
        )
    }

    fn lex_invalid_exponent(&mut self) -> LexResult<'a> {
        let start = self.position;
        let error = if self.is_at(0, b'_') {
            DiagnosticKind::InvalidFloatingPointExponentCharacter
        } else if self.advance_if(is_valid_identifier_continuation) {
            DiagnosticKind::InvalidFloatingPointExponentDigit
        } else {
            DiagnosticKind::ExpectedDigitInFloatLiteral
        };
        self.advance_while(is_valid_identifier_continuation);
        LexResult::failing(TokenKind::FloatLiteral, error, start)
    }

    fn lex_hex_number(&mut self) -> LexResult<'a> {
        self.position += 2;
        let is_at_hex_digit = self.peek().is_some_and(is_hex_digit);
        if !is_at_hex_digit {
            let start = self.position;
            let is_at_identifier = self
                .peek()
                .is_some_and(|byte| is_valid_identifier_continuation(char::from(byte)));
            if !is_at_identifier {
                return LexResult::failing(
                    TokenKind::IntegerLiteral,
                    DiagnosticKind::ExpectedHexDigitInHexLiteral,
                    start,
                );
            }
            self.advance_while(is_valid_identifier_continuation);
            return LexResult::failing(
                TokenKind::IntegerLiteral,
                DiagnosticKind::InvalidHexDigitInIntegerLiteral,
                start,
            );
        }
        self.advance_while_byte(is_hex_or_underscore);
        match self.peek() {
            Some(b'.') => self.lex_hex_fraction(),
            Some(b'p' | b'P') => self.lex_hex_exponent(None),
            _ => self.finish_number(
                TokenKind::IntegerLiteral,
                DiagnosticKind::InvalidHexDigitInIntegerLiteral,
            ),
        }
    }

    fn lex_hex_fraction(&mut self) -> LexResult<'a> {
        let integer = LexResult::new(TokenKind::IntegerLiteral);
        let dot = self.position;
        self.position += 1;
        if self.peek().is_some_and(|byte| !is_hex_digit(byte)) {
            self.position = dot;
            return integer;
        }
        self.advance_while_byte(is_hex_or_underscore);
        if matches!(self.peek(), Some(b'p' | b'P')) {
            return self.lex_hex_exponent(Some(dot));
        }
        if self.peek_at(1).is_some_and(|byte| !is_digit(byte)) {
            self.position = dot;
            return integer;
        }
        integer.with_error(Some(LexingDiagnostic::new(
            DiagnosticKind::ExpectedBinaryExponentInHexFloatLiteral,
            self.position,
        )))
    }

    fn lex_hex_exponent(&mut self, dot: Option<usize>) -> LexResult<'a> {
        self.position += 1;
        let is_signed = self.advance_over_sign();
        if self.peek().is_none_or(is_digit) {
            return self.lex_exponent_digits();
        }
        if let Some(dot) = dot
            && !is_signed
            && (self.bytes().get(dot + 1)).is_some_and(|byte| !is_digit(*byte))
        {
            self.position = dot;
            return LexResult::new(TokenKind::IntegerLiteral);
        }
        self.lex_invalid_exponent()
    }
}
