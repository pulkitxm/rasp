mod attributes;
mod availability;
mod bindings;
mod closures;
mod conditional_expressions;
mod declarations;
mod directives;
mod expressions;
mod generics;
mod key_paths;
mod look;
mod look_skip;
mod look_types;
mod modifiers;
mod names;
mod nominals;
mod operators;
mod parameters;
mod patterns;
mod recovery;
mod spec;
mod specifiers;
mod statements;
mod strings;
mod top_level;
mod types;
mod validate;

pub use look::{Look, LoopProgress, is_contextual_punctuator};
pub use spec::{SpecSet, TokenSpec};
pub use top_level::{parse_source_file, parse_source_file_despite_warnings};
pub use validate::validate;

use crate::arena::Arena;
use crate::lexer::{LexerErrorKind, StateTransition, parse_trivia};
use crate::location::SourceLocations;
use crate::syntax::{Raw, RawToken, SyntaxKind, TokenKind};

const MAXIMUM_NESTING_LEVEL: usize = 256;
const MAXIMUM_RECURSION: usize = 1000;
const MAXIMUM_TREE_DEPTH: u32 = 5000;
const NESTED_TOO_DEEPLY: &str = "structure nesting level exceeded maximum";
pub const INCOMPLETE_TREE: &str = "the syntax tree is not complete";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub offset: usize,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for SyntaxError {}

impl SyntaxError {
    pub fn is_nested_too_deeply(&self) -> bool {
        self.message == NESTED_TOO_DEEPLY
    }
}

impl ParseError {
    pub fn at(self, source: &str) -> SyntaxError {
        let locations = SourceLocations::new(source);
        SyntaxError {
            line: locations.line(self.offset),
            column: locations.column(self.offset),
            message: self.message,
        }
    }
}

pub type PResult<T> = Result<T, ParseError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageMode {
    Swift5,
    Swift6,
}

#[derive(Debug)]
pub struct Parser<'a> {
    pub arena: &'a Arena,
    look: Look<'a>,
    language_mode: LanguageMode,
    nesting_level: usize,
    recursion: usize,
    error: Option<ParseError>,
    ignores_warnings: bool,
}

impl<'a> std::ops::Deref for Parser<'a> {
    type Target = Look<'a>;

    fn deref(&self) -> &Self::Target {
        &self.look
    }
}

impl<'a> Parser<'a> {
    pub fn new(arena: &'a Arena, source: &'a str, language_mode: LanguageMode) -> Self {
        Self {
            arena,
            language_mode,
            look: Look::new(arena, source),
            nesting_level: 0,
            recursion: 0,
            error: None,
            ignores_warnings: false,
        }
    }

    pub const fn ignoring_warnings(mut self) -> Self {
        self.ignores_warnings = true;
        self
    }

    pub fn finish(self) -> PResult<()> {
        self.error.map_or(Ok(()), Err)
    }

    pub fn error<T>(&self, message: impl Into<String>) -> PResult<T> {
        Err(ParseError {
            offset: self.current.start + self.current.leading_len,
            message: message.into(),
        })
    }

    pub fn expected<T>(&self, what: &str) -> PResult<T> {
        self.error(format!("expected {what}"))
    }

    pub fn layout(&self, kind: SyntaxKind, children: &[Option<Raw<'a>>]) -> Raw<'a> {
        self.arena.raw_layout(kind, children)
    }

    pub fn collection(&self, kind: SyntaxKind, elements: &[Raw<'a>]) -> Raw<'a> {
        let children: Vec<_> = elements.iter().copied().map(Some).collect();
        self.arena.raw_layout(kind, &children)
    }

    pub fn perform(&mut self, transition: StateTransition<'a>) {
        self.look.perform(transition);
    }

    fn adjust_nesting_level(&mut self, kind: TokenKind) {
        match kind {
            TokenKind::LeftAngle
            | TokenKind::LeftBrace
            | TokenKind::LeftParen
            | TokenKind::LeftSquare
            | TokenKind::PoundIf => self.nesting_level += 1,
            TokenKind::RightAngle
            | TokenKind::RightBrace
            | TokenKind::RightParen
            | TokenKind::RightSquare
            | TokenKind::PoundEndif => self.nesting_level = self.nesting_level.saturating_sub(1),
            _ => {}
        }
    }

    fn deeper<T>(&mut self, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.recursion == MAXIMUM_RECURSION {
            return self.error(NESTED_TOO_DEEPLY);
        }
        self.recursion += 1;
        let parsed = parse(self);
        self.recursion -= 1;
        parsed
    }

    pub fn check_nesting(&self) -> PResult<()> {
        if self.nesting_level > MAXIMUM_NESTING_LEVEL {
            return self.error(NESTED_TOO_DEEPLY);
        }
        Ok(())
    }

    fn reported_message(&self, kind: LexerErrorKind<'a>) -> Option<&'a str> {
        match kind {
            LexerErrorKind::EditorPlaceholder => None,
            LexerErrorKind::Other(message) => Some(message),
            LexerErrorKind::Warning(message) => (!self.ignores_warnings).then_some(message),
        }
    }

    pub fn consume_any_token(&mut self) -> Raw<'a> {
        self.consume_any_token_as(self.current.kind)
    }

    pub fn consume_any_token_as(&mut self, kind: TokenKind) -> Raw<'a> {
        self.adjust_nesting_level(kind);
        let lexeme = self.look.current;
        if let Some(error) = lexeme.error
            && let Some(message) = self.reported_message(error.kind)
            && self.error.is_none()
        {
            self.error = Some(ParseError {
                offset: lexeme.start + error.byte_offset,
                message: message.to_owned(),
            });
        }
        let token = self.arena.raw_token(RawToken {
            kind,
            keyword: (kind == TokenKind::Keyword)
                .then_some(lexeme.keyword)
                .flatten(),
            present: true,
            text: lexeme.text(),
            leading: parse_trivia(self.arena, lexeme.leading_text(), true),
            trailing: parse_trivia(self.arena, lexeme.trailing_text(), false),
        });
        self.look.skip_token();
        token
    }

    pub fn eat(&mut self, spec: TokenSpec) -> Raw<'a> {
        let kind = spec.remapping.unwrap_or(match spec.keyword {
            Some(_) => TokenKind::Keyword,
            None => self.current.kind,
        });
        self.consume_any_token_as(kind)
    }

    pub fn consume_if(&mut self, set: impl SpecSet) -> Option<Raw<'a>> {
        let spec = self.look.find(set)?;
        Some(self.eat(spec))
    }

    pub fn consume_if_contextual_punctuator(
        &mut self,
        name: &str,
        remapping: Option<TokenKind>,
    ) -> Option<Raw<'a>> {
        self.at_contextual_punctuator(name)
            .then(|| self.consume_any_token_as(remapping.unwrap_or(self.current.kind)))
    }

    pub fn consume_if_followed_by(
        &mut self,
        first: impl SpecSet,
        second: impl SpecSet,
    ) -> Option<(Raw<'a>, Raw<'a>)> {
        if self.at(first) && self.peek_at(second) {
            let first = self.consume_any_token();
            Some((first, self.consume_any_token()))
        } else {
            None
        }
    }

    pub fn consume_prefix(&mut self, prefix: &str, kind: TokenKind) -> Raw<'a> {
        let lexeme = self.look.current;
        if lexeme.text() == prefix {
            return self.consume_any_token_as(kind);
        }
        self.adjust_nesting_level(kind);
        let token = self.arena.raw_token(RawToken {
            kind,
            keyword: None,
            present: true,
            text: lexeme.text().get(..prefix.len()).unwrap_or(lexeme.text()),
            leading: parse_trivia(self.arena, lexeme.leading_text(), true),
            trailing: &[],
        });
        self.look.skip_prefix(prefix);
        token
    }

    pub fn consume_if_prefix(&mut self, prefix: &str, kind: TokenKind) -> Option<Raw<'a>> {
        self.at_prefix(prefix)
            .then(|| self.consume_prefix(prefix, kind))
    }

    pub fn expect(&mut self, set: impl SpecSet, what: &str) -> PResult<Raw<'a>> {
        match self.consume_if(set) {
            Some(token) => Ok(token),
            None => self.expected(what),
        }
    }

    pub fn expect_prefix(&mut self, prefix: &str, kind: TokenKind) -> PResult<Raw<'a>> {
        match self.consume_if_prefix(prefix, kind) {
            Some(token) => Ok(token),
            None => self.expected(&format!("'{prefix}'")),
        }
    }

    pub fn expect_identifier(
        &mut self,
        allow_self_or_capital_self: bool,
        allow_keywords: bool,
    ) -> PResult<Raw<'a>> {
        use crate::syntax::Keyword;
        if let Some(identifier) = self.consume_if(TokenKind::Identifier) {
            return Ok(identifier);
        }
        if allow_keywords && self.current.is_lexer_classified_keyword() {
            return Ok(self.consume_any_token_as(TokenKind::Identifier));
        }
        if allow_self_or_capital_self
            && let Some(token) = self.consume_if([
                TokenSpec::from(Keyword::SelfKw).remapped(TokenKind::Identifier),
                TokenSpec::from(Keyword::CapSelf).remapped(TokenKind::Identifier),
            ])
        {
            return Ok(token);
        }
        self.expected("identifier")
    }

    pub fn consume_member_period(&mut self, previous: Option<Raw<'a>>) -> PResult<Raw<'a>> {
        let before = previous.is_some_and(has_trailing_trivia) || self.current.leading_len > 0;
        let after = self.current.trailing_len > 0 || self.peek().leading_len > 0;
        if !before && after {
            return self.error("extraneous whitespace after '.' is not permitted");
        }
        Ok(self.consume_any_token())
    }
}

fn has_trailing_trivia(raw: Raw<'_>) -> bool {
    match raw.token() {
        Some(token) => !token.trailing.is_empty(),
        None => raw
            .children()
            .iter()
            .rev()
            .flatten()
            .find(|child| child.byte_len > 0)
            .is_some_and(|child| has_trailing_trivia(child)),
    }
}
