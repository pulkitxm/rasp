use super::{LexerError, LexerErrorKind};
use crate::arena::Arena;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    EditorPlaceholder,
    EqualMustHaveConsistentWhitespaceOnBothSides,
    ExpectedBinaryExponentInHexFloatLiteral,
    ExpectedClosingBraceInUnicodeEscape,
    ExpectedDigitInFloatLiteral,
    ExpectedHexCodeInUnicodeEscape,
    ExpectedHexDigitInHexLiteral,
    InvalidBackslashInRawIdentifier,
    InvalidBinaryDigitInIntegerLiteral,
    InvalidCharacter,
    InvalidDecimalDigitInIntegerLiteral,
    InvalidEscapeSequenceInStringLiteral,
    InvalidFloatingPointExponentCharacter,
    InvalidFloatingPointExponentDigit,
    InvalidHexDigitInIntegerLiteral,
    InvalidIdentifierStartCharacter,
    InvalidNumberOfHexDigitsInUnicodeEscape,
    InvalidOctalDigitInIntegerLiteral,
    InvalidWhitespaceInRawIdentifier,
    MultilineRegexClosingNotOnNewline,
    NonBreakingSpace,
    NulCharacter,
    RawIdentifierCannotBeAllWhitespace,
    RawIdentifierCannotBeEmpty,
    RawIdentifierCannotBeOperator,
    SourceConflictMarker,
    SpaceAtEndOfRegexLiteral,
    SpaceAtStartOfRegexLiteral,
    TokenDiagnosticOffsetOverflow,
    UnexpectedBlockCommentEnd,
    UnicodeCurlyQuote,
    UnprintableAsciiCharacter,
    UnterminatedBlockComment,
}

impl DiagnosticKind {
    const fn severity(self) -> Severity {
        match self {
            Self::NonBreakingSpace | Self::NulCharacter => Severity::Warning,
            _ => Severity::Error,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Self::EditorPlaceholder => "editor placeholder in source file",
            Self::EqualMustHaveConsistentWhitespaceOnBothSides => {
                "'=' must have consistent whitespace on both sides"
            }
            Self::ExpectedBinaryExponentInHexFloatLiteral => {
                "hexadecimal floating point literal must end with an exponent"
            }
            Self::ExpectedClosingBraceInUnicodeEscape => "expected '}' in \\u{...} escape sequence",
            Self::ExpectedDigitInFloatLiteral => "expected a digit in floating point exponent",
            Self::ExpectedHexCodeInUnicodeEscape => {
                "expected hexadecimal code in \\u{...} escape sequence"
            }
            Self::ExpectedHexDigitInHexLiteral => {
                "expected hexadecimal digit (0-9, A-F) in integer literal"
            }
            Self::InvalidBackslashInRawIdentifier => "a raw identifier cannot contain a backslash",
            Self::InvalidBinaryDigitInIntegerLiteral => {
                "is not a valid binary digit (0 or 1) in integer literal"
            }
            Self::InvalidCharacter => "invalid character in source file",
            Self::InvalidDecimalDigitInIntegerLiteral => "is not a valid digit in integer literal",
            Self::InvalidEscapeSequenceInStringLiteral => "invalid escape sequence in literal",
            Self::InvalidFloatingPointExponentCharacter => {
                "is not a valid first character in floating point exponent"
            }
            Self::InvalidFloatingPointExponentDigit => {
                "is not a valid digit in floating point exponent"
            }
            Self::InvalidHexDigitInIntegerLiteral => {
                "is not a valid hexadecimal digit (0-9, A-F) in integer literal"
            }
            Self::InvalidIdentifierStartCharacter => {
                "an identifier cannot begin with this character"
            }
            Self::InvalidNumberOfHexDigitsInUnicodeEscape => {
                "\\u{...} escape sequence expects between 1 and 8 hex digits"
            }
            Self::InvalidOctalDigitInIntegerLiteral => {
                "is not a valid octal digit (0-7) in integer literal"
            }
            Self::InvalidWhitespaceInRawIdentifier => "invalid whitespace found in raw identifier",
            Self::MultilineRegexClosingNotOnNewline => {
                "multi-line regex closing delimiter must appear on new line"
            }
            Self::NonBreakingSpace => "non-breaking space (U+00A0) used instead of regular space",
            Self::NulCharacter => "nul character embedded in middle of file",
            Self::RawIdentifierCannotBeAllWhitespace => {
                "a raw identifier cannot contain only whitespace characters"
            }
            Self::RawIdentifierCannotBeEmpty => "a raw identifier cannot be empty",
            Self::RawIdentifierCannotBeOperator => {
                "a raw identifier cannot contain only operator characters"
            }
            Self::SourceConflictMarker => "source control conflict marker in source file",
            Self::SpaceAtEndOfRegexLiteral => "bare slash regex literal may not end with space",
            Self::SpaceAtStartOfRegexLiteral => "bare slash regex literal may not start with space",
            Self::TokenDiagnosticOffsetOverflow => {
                "the lexer discovered an error in this token but was not able to represent its \
                 offset due to overflow; please split the token"
            }
            Self::UnexpectedBlockCommentEnd => "unexpected end of block comment",
            Self::UnicodeCurlyQuote => "unicode curly quote found; use '\"' instead",
            Self::UnprintableAsciiCharacter => "unprintable ASCII character found in source file",
            Self::UnterminatedBlockComment => "unterminated '/*' comment",
        }
    }

    const fn names_the_character(self) -> bool {
        matches!(
            self,
            Self::InvalidBinaryDigitInIntegerLiteral
                | Self::InvalidDecimalDigitInIntegerLiteral
                | Self::InvalidFloatingPointExponentCharacter
                | Self::InvalidFloatingPointExponentDigit
                | Self::InvalidHexDigitInIntegerLiteral
                | Self::InvalidOctalDigitInIntegerLiteral
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexingDiagnostic {
    pub kind: DiagnosticKind,
    pub position: usize,
}

impl LexingDiagnostic {
    pub const fn new(kind: DiagnosticKind, position: usize) -> Self {
        Self { kind, position }
    }

    pub const fn token_diagnostic(self, token_start: usize) -> Self {
        if self.position - token_start > u16::MAX as usize {
            return Self::new(DiagnosticKind::TokenDiagnosticOffsetOverflow, token_start);
        }
        self
    }

    pub fn lexer_error<'a>(
        self,
        token_start: usize,
        token_text: &'a str,
        arena: &'a Arena,
    ) -> LexerError<'a> {
        let byte_offset = self.position - token_start;
        let kind = if self.kind == DiagnosticKind::EditorPlaceholder {
            LexerErrorKind::EditorPlaceholder
        } else if self.kind.names_the_character() {
            let character = token_text
                .get(byte_offset..)
                .and_then(|text| text.chars().next())
                .unwrap_or(char::REPLACEMENT_CHARACTER);
            LexerErrorKind::Other(arena.str(&format!("'{character}' {}", self.kind.message())))
        } else {
            match self.kind {
                DiagnosticKind::NonBreakingSpace | DiagnosticKind::NulCharacter => {
                    LexerErrorKind::Warning(self.kind.message())
                }
                kind => LexerErrorKind::Other(kind.message()),
            }
        };
        LexerError { kind, byte_offset }
    }
}

pub fn combining(
    lhs: Option<LexingDiagnostic>,
    rhs: Option<LexingDiagnostic>,
) -> Option<LexingDiagnostic> {
    match (lhs, rhs) {
        (Some(left), Some(right)) if right.kind.severity() > left.kind.severity() => rhs,
        (Some(_), _) => lhs,
        (None, _) => rhs,
    }
}
