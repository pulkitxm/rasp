use super::diagnostic::{DiagnosticKind, LexingDiagnostic, combining};
use super::state::{State, StateStack, StateTransition};
use super::unicode::{
    is_ascii_identifier_start, is_operator_start, is_valid_identifier_continuation,
    is_valid_identifier_start,
};
use super::{Lexeme, LexerError};
use crate::arena::Arena;
use crate::syntax::{Keyword, TokenKind};

const BYTES_SCANNED_AT_ONCE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriviaLexingMode {
    Normal,
    NoNewlines,
    EscapedNewlineInMultiLineStringLiteral,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TriviaResult {
    pub contains_newline: bool,
    pub error: Option<LexingDiagnostic>,
}

#[derive(Clone, Copy, Debug)]
pub struct LexResult<'a> {
    pub kind: TokenKind,
    pub keyword: Option<Keyword>,
    pub error: Option<LexingDiagnostic>,
    pub transition: Option<StateTransition<'a>>,
    pub trailing_trivia_lexing_mode: Option<TriviaLexingMode>,
    pub ends_with_newline: bool,
}

impl<'a> LexResult<'a> {
    pub const fn new(kind: TokenKind) -> Self {
        Self {
            kind,
            keyword: None,
            error: None,
            transition: None,
            trailing_trivia_lexing_mode: None,
            ends_with_newline: false,
        }
    }

    pub const fn failing(kind: TokenKind, error: DiagnosticKind, position: usize) -> Self {
        Self::new(kind).with_error(Some(LexingDiagnostic::new(error, position)))
    }

    #[must_use]
    pub const fn with_error(mut self, error: Option<LexingDiagnostic>) -> Self {
        self.error = error;
        self
    }

    #[must_use]
    pub const fn with_transition(mut self, transition: StateTransition<'a>) -> Self {
        self.transition = Some(transition);
        self
    }
}

#[derive(Debug)]
pub enum UnknownCharacters<'a> {
    Trivia(LexingDiagnostic),
    LexemeContents(LexResult<'a>),
}

#[derive(Clone, Copy, Debug)]
pub struct Cursor<'a> {
    source: &'a str,
    pub(super) position: usize,
    states: StateStack<'a>,
    pub(super) previous_token_kind: Option<TokenKind>,
    pub(super) previous_keyword: Option<Keyword>,
    previous_lexeme_ends_with_newline: bool,
}

impl<'a> Cursor<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            states: StateStack::default(),
            previous_token_kind: None,
            previous_keyword: None,
            previous_lexeme_ends_with_newline: false,
        }
    }

    pub(super) fn restarted_at(&self, position: usize) -> Self {
        Self {
            position,
            ..Self::new(self.source)
        }
    }

    pub fn next_token(&mut self, arena: &'a Arena) -> Lexeme<'a> {
        let cursor = *self;
        let start = self.position;
        let leading = self.lex_trivia_in(self.current_state().leading_trivia_lexing_mode());
        let text_start = self.position;

        let is_at_start_of_line = self.previous_lexeme_ends_with_newline
            || leading.is_some_and(|trivia| trivia.contains_newline);

        let result = self.lex_in_current_state(arena);
        if let Some(transition) = result.transition {
            self.states.perform(transition, arena);
        }

        let text_end = self.position;
        let state = self.current_state();
        let trailing = self.lex_trivia_in(
            result
                .trailing_trivia_lexing_mode
                .or(state.trailing_trivia_lexing_mode()),
        );
        self.previous_lexeme_ends_with_newline =
            trailing.map_or(result.ends_with_newline, |trivia| trivia.contains_newline);
        if state.should_pop_when_reaching_newline_in_trailing_trivia() && self.is_at_newline() {
            self.states.perform(StateTransition::Pop, arena);
        }
        self.previous_token_kind = Some(result.kind);
        self.previous_keyword = result.keyword.filter(|_| result.kind == TokenKind::Keyword);

        let errors = [
            leading.and_then(|trivia| trivia.error),
            trailing.and_then(|trivia| trivia.error),
            result.error,
        ];
        Lexeme {
            kind: result.kind,
            keyword: result.keyword,
            is_at_start_of_line,
            error: self.combined_error(errors, start, arena),
            source: self.source,
            start,
            leading_len: text_start - start,
            text_len: text_end - text_start,
            trailing_len: self.position - text_end,
            cursor,
        }
    }

    fn lex_trivia_in(&mut self, mode: Option<TriviaLexingMode>) -> Option<TriviaResult> {
        mode.map(|mode| self.lex_trivia(mode))
    }

    fn combined_error(
        &self,
        errors: [Option<LexingDiagnostic>; 3],
        start: usize,
        arena: &'a Arena,
    ) -> Option<LexerError<'a>> {
        errors
            .into_iter()
            .map(|error| error.map(|error| error.token_diagnostic(start)))
            .fold(None, combining)
            .map(|error| error.lexer_error(start, self.text_from(start), arena))
    }

    pub const fn skip_bytes(&mut self, count: usize) {
        self.position += count;
    }

    pub fn perform(&mut self, transition: StateTransition<'a>, arena: &'a Arena) {
        self.states.perform(transition, arena);
    }

    pub fn has_progressed(&self, previous: &Self) -> bool {
        self.position != previous.position || self.states.has_progressed(previous.states)
    }

    pub fn current_state(&self) -> State<'a> {
        self.states.current_state()
    }

    fn lex_in_current_state(&mut self, arena: &'a Arena) -> LexResult<'a> {
        match self.current_state() {
            State::Normal => self.lex_normal(false),
            State::PreferRegexOverBinaryOperator => {
                let result = self.lex_normal(true);
                self.states.perform(StateTransition::Pop, arena);
                result
            }
            State::AfterRawStringDelimiter { delimiter_length } => {
                self.lex_after_raw_string_delimiter(delimiter_length)
            }
            State::InStringLiteral {
                kind,
                delimiter_length,
            } => self.lex_in_string_literal(kind, delimiter_length),
            State::AfterStringLiteral { kind, .. } => self.lex_after_string_literal(kind),
            State::AfterClosingStringQuote => self.lex_after_closing_string_quote(),
            State::InStringInterpolationStart { kind } => {
                self.lex_in_string_interpolation_start(kind)
            }
            State::InStringInterpolation { kind, paren_count } => {
                self.lex_in_string_interpolation(kind, paren_count)
            }
            State::InRegexLiteral { index, lexemes } => self.lex_in_regex_literal(index, lexemes),
        }
    }

    pub(super) fn lex_normal(&mut self, prefer_regex_over_binary_operator: bool) -> LexResult<'a> {
        let Some(byte) = self.peek() else {
            return LexResult::new(TokenKind::EndOfFile);
        };
        match byte {
            b'@' => self.lex_punctuation(TokenKind::AtSign),
            b'{' => self.lex_punctuation(TokenKind::LeftBrace),
            b'[' => self.lex_punctuation(TokenKind::LeftSquare),
            b'(' => self.lex_punctuation(TokenKind::LeftParen),
            b'}' => self.lex_punctuation(TokenKind::RightBrace),
            b']' => self.lex_punctuation(TokenKind::RightSquare),
            b')' => self.lex_punctuation(TokenKind::RightParen),
            b',' => self.lex_punctuation(TokenKind::Comma),
            b';' => self.lex_punctuation(TokenKind::Semicolon),
            b'\\' => self.lex_punctuation(TokenKind::Backslash),
            b':' => self.lex_normal_colon(),
            b'#' => self.lex_normal_pound(),
            b'!' | b'?' => self
                .lex_postfix_optional_chain()
                .unwrap_or_else(|| self.lex_operator_identifier(prefer_regex_over_binary_operator)),
            b'<' => self
                .try_lex_editor_placeholder()
                .unwrap_or_else(|| self.lex_operator_identifier(prefer_regex_over_binary_operator)),
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => self.lex_identifier(),
            b'$' => self.lex_dollar_identifier(),
            b'0'..=b'9' => self.lex_number(),
            b'\'' | b'"' => self.lex_string_quote(None, 0),
            b'`' => self.lex_escaped_identifier(),
            _ => self.lex_normal_miscellaneous(prefer_regex_over_binary_operator),
        }
    }

    pub(super) const fn lex_punctuation(&mut self, kind: TokenKind) -> LexResult<'a> {
        self.position += 1;
        LexResult::new(kind)
    }

    fn lex_normal_colon(&mut self) -> LexResult<'a> {
        self.position += 1;
        if self.advance_matching(b':') {
            return LexResult::new(TokenKind::ColonColon);
        }
        LexResult::new(TokenKind::Colon)
    }

    fn lex_normal_pound(&mut self) -> LexResult<'a> {
        if self.is_at_start_of_file() && self.is_at(1, b'!') {
            self.advance_to_end_of_line();
            return LexResult::new(TokenKind::Shebang);
        }
        if let Some(delimiter_length) = self.advance_if_opening_raw_string_delimiter() {
            return LexResult::new(TokenKind::RawStringPoundDelimiter).with_transition(
                StateTransition::Push(State::AfterRawStringDelimiter { delimiter_length }),
            );
        }
        self.lex_regex_literal()
            .unwrap_or_else(|| self.lex_magic_pound_literal())
    }

    fn lex_normal_miscellaneous(
        &mut self,
        prefer_regex_over_binary_operator: bool,
    ) -> LexResult<'a> {
        let scalar = self.peek_scalar();
        if scalar.is_some_and(is_valid_identifier_start) {
            return self.lex_identifier();
        }
        if scalar.is_some_and(is_operator_start) {
            return self.lex_operator_identifier(prefer_regex_over_binary_operator);
        }
        match self.lex_unknown() {
            UnknownCharacters::LexemeContents(result) => result,
            UnknownCharacters::Trivia(error) => {
                LexResult::new(TokenKind::Unknown).with_error(Some(error))
            }
        }
    }

    fn lex_magic_pound_literal(&mut self) -> LexResult<'a> {
        self.position += 1;
        let mut end = *self;
        end.advance_while_byte(is_ascii_identifier_start);
        let kind = match end.text_from(self.position) {
            "sourceLocation" => TokenKind::PoundSourceLocation,
            "if" => TokenKind::PoundIf,
            "else" => TokenKind::PoundElse,
            "elseif" => TokenKind::PoundElseif,
            "endif" => TokenKind::PoundEndif,
            "available" => TokenKind::PoundAvailable,
            "unavailable" => TokenKind::PoundUnavailable,
            _ => return LexResult::new(TokenKind::Pound),
        };
        self.position = end.position;
        LexResult::new(kind)
    }

    pub(super) fn lex_unknown(&mut self) -> UnknownCharacters<'a> {
        let start = self.position;
        if self.advance_if(is_valid_identifier_continuation) {
            self.advance_while(is_valid_identifier_continuation);
            return UnknownCharacters::LexemeContents(LexResult::failing(
                TokenKind::Identifier,
                DiagnosticKind::InvalidIdentifierStartCharacter,
                start,
            ));
        }
        let trivia = |kind| UnknownCharacters::Trivia(LexingDiagnostic::new(kind, start));
        let curly_quote = |kind| {
            UnknownCharacters::LexemeContents(LexResult::failing(
                kind,
                DiagnosticKind::UnicodeCurlyQuote,
                start,
            ))
        };
        match self.advance_scalar() {
            Some('\u{A0}') => {
                self.advance_while(|scalar| scalar == '\u{A0}');
                trivia(DiagnosticKind::NonBreakingSpace)
            }
            Some('\u{201D}') => curly_quote(TokenKind::Unknown),
            Some('\u{201C}') => {
                if let Some(end) = self.find_end_of_curly_quote_string_literal() {
                    self.position = end;
                }
                curly_quote(TokenKind::Identifier)
            }
            Some('\0') => trivia(DiagnosticKind::NulCharacter),
            _ => trivia(DiagnosticKind::InvalidCharacter),
        }
    }

    pub(super) fn lex_misplaced(&mut self) -> LexResult<'a> {
        let start = self.position;
        self.advance_scalar();
        LexResult::failing(TokenKind::Unknown, DiagnosticKind::InvalidCharacter, start)
    }

    pub(super) const fn bytes(&self) -> &'a [u8] {
        self.source.as_bytes()
    }

    pub(super) fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix.as_bytes())
    }

    pub(super) fn text_from(&self, start: usize) -> &'a str {
        self.source.get(start..self.position).unwrap_or_default()
    }

    pub(super) fn previous(&self) -> u8 {
        let previous = self.position.checked_sub(1);
        previous
            .and_then(|position| self.bytes().get(position))
            .map_or(0, |byte| *byte)
    }

    pub(super) const fn is_at_end_of_file(&self) -> bool {
        self.position >= self.source.len()
    }

    fn is_at_start_of_file(&self) -> bool {
        let is_at_start =
            self.previous() == 0 || self.source.get(..self.position) == Some("\u{feff}");
        !self.is_at_end_of_file() && is_at_start
    }

    pub(super) fn is_at_newline(&self) -> bool {
        matches!(self.peek(), Some(b'\n' | b'\r'))
    }

    fn rest(&self) -> &'a [u8] {
        self.bytes().get(self.position..).unwrap_or_default()
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.bytes().get(self.position).copied()
    }

    pub(super) fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes().get(self.position + offset).copied()
    }

    pub(super) fn is_at(&self, offset: usize, byte: u8) -> bool {
        self.peek_at(offset) == Some(byte)
    }

    pub(super) fn peek_scalar(&self) -> Option<char> {
        self.source.get(self.position..)?.chars().next()
    }

    pub(super) fn advance_matching(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.position += usize::from(found);
        found
    }

    pub(super) fn advance_scalar(&mut self) -> Option<char> {
        let scalar = self.peek_scalar()?;
        self.position += scalar.len_utf8();
        Some(scalar)
    }

    pub(super) fn advance_if(&mut self, predicate: impl Fn(char) -> bool) -> bool {
        match self.peek_scalar() {
            Some(scalar) if predicate(scalar) => {
                self.position += scalar.len_utf8();
                true
            }
            _ => false,
        }
    }

    pub(super) fn advance_while(&mut self, predicate: impl Fn(char) -> bool) {
        while self.advance_if(&predicate) {}
    }

    pub(super) fn advance_while_byte(&mut self, predicate: impl Fn(u8) -> bool) {
        while self.peek().is_some_and(&predicate) {
            self.position += 1;
        }
    }

    pub(super) fn advance_until_byte(&mut self, stop: impl Fn(u8) -> bool) {
        for chunk in self.rest().as_chunks::<BYTES_SCANNED_AT_ONCE>().0 {
            if chunk.iter().fold(false, |found, byte| found | stop(*byte)) {
                break;
            }
            self.position += BYTES_SCANNED_AT_ONCE;
        }
        self.advance_while_byte(|byte| !stop(byte));
    }

    pub(super) fn advance_to_end_of_line(&mut self) {
        self.advance_until_byte(|byte| byte == b'\n' || byte == b'\r');
    }
}
