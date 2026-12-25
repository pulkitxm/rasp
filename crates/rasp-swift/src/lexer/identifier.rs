use super::cursor::{Cursor, LexResult};
use super::diagnostic::{DiagnosticKind, LexingDiagnostic};
use super::unicode::{
    is_ascii_identifier_continue, is_digit, is_forbidden_raw_identifier_whitespace,
    is_operator_continuation, is_operator_start, is_permitted_raw_identifier_whitespace,
    is_unprintable_ascii, is_valid_identifier_continuation,
};
use crate::syntax::{Keyword, TokenKind};

impl<'a> Cursor<'a> {
    pub(super) fn lex_identifier(&mut self) -> LexResult<'a> {
        let start = self.position;
        self.advance_scalar();
        self.advance_while_byte(is_ascii_identifier_continue);
        self.advance_while(is_valid_identifier_continuation);

        let text = self.text_from(start);
        let keyword = Keyword::from_text(text);
        let kind = if keyword.is_some_and(Keyword::is_lexer_classified) {
            TokenKind::Keyword
        } else if text == "_" {
            TokenKind::Wildcard
        } else {
            TokenKind::Identifier
        };
        LexResult {
            keyword,
            ..LexResult::new(kind)
        }
    }

    pub(super) fn lex_escaped_identifier(&mut self) -> LexResult<'a> {
        let quote = self.position;
        self.position += 1;
        let start = self.position;
        self.advance_until_byte(|byte| byte == b'`' || byte == b'\n' || byte == b'\r');
        let text = self.text_from(start);
        if !self.advance_matching(b'`') {
            self.position = start;
            return LexResult::new(TokenKind::Backtick);
        }
        LexResult::new(TokenKind::Identifier).with_error(raw_identifier_error(text, quote))
    }

    pub(super) fn lex_dollar_identifier(&mut self) -> LexResult<'a> {
        self.position += 1;
        self.advance_while_byte(is_digit);
        let digits_end = self.position;
        self.advance_while(is_valid_identifier_continuation);
        LexResult::new(if self.position == digits_end {
            TokenKind::DollarIdentifier
        } else {
            TokenKind::Identifier
        })
    }

    pub(super) fn try_lex_editor_placeholder(&mut self) -> Option<LexResult<'a>> {
        if !self.is_at(1, b'#') {
            return None;
        }
        let start = self.position;
        let mut end = *self;
        end.position += 2;
        loop {
            end.advance_until_byte(|byte| byte == b'\n' || byte == b'<' || byte == b'#');
            match (end.peek()?, end.peek_at(1)) {
                (b'\n', _) | (b'<', Some(b'#')) => return None,
                (b'#', Some(b'>')) => {
                    self.position = end.position + 2;
                    return Some(LexResult::failing(
                        TokenKind::Identifier,
                        DiagnosticKind::EditorPlaceholder,
                        start,
                    ));
                }
                _ => end.position += 1,
            }
        }
    }
}

fn raw_identifier_error(text: &str, quote: usize) -> Option<LexingDiagnostic> {
    if !text.is_empty() && text.bytes().all(is_ascii_identifier_continue) {
        return None;
    }
    let invalid_character = text.char_indices().find_map(|(offset, scalar)| {
        let kind = raw_identifier_character_error(scalar)?;
        Some(LexingDiagnostic::new(kind, quote + 1 + offset))
    });
    invalid_character.or_else(|| {
        Some(LexingDiagnostic::new(
            raw_identifier_text_error(text)?,
            quote,
        ))
    })
}

const fn raw_identifier_character_error(scalar: char) -> Option<DiagnosticKind> {
    if is_forbidden_raw_identifier_whitespace(scalar) {
        Some(DiagnosticKind::InvalidWhitespaceInRawIdentifier)
    } else if scalar == '\\' {
        Some(DiagnosticKind::InvalidBackslashInRawIdentifier)
    } else if is_unprintable_ascii(scalar) {
        Some(DiagnosticKind::UnprintableAsciiCharacter)
    } else {
        None
    }
}

fn raw_identifier_text_error(text: &str) -> Option<DiagnosticKind> {
    let mut scalars = text.chars();
    if text.is_empty() {
        Some(DiagnosticKind::RawIdentifierCannotBeEmpty)
    } else if text.chars().all(is_permitted_raw_identifier_whitespace) {
        Some(DiagnosticKind::RawIdentifierCannotBeAllWhitespace)
    } else if scalars.next().is_some_and(is_operator_start) && scalars.all(is_operator_continuation)
    {
        Some(DiagnosticKind::RawIdentifierCannotBeOperator)
    } else {
        None
    }
}
