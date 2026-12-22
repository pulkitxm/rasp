use super::look::Look;
use super::spec::{SpecSet, TokenSpec};
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, TokenKind};

const MAXIMUM_RECURSION_DEPTH: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TokenPrecedence {
    UnknownToken,
    IdentifierLike,
    ExprKeyword,
    WeakBracketed,
    WeakPunctuator,
    MediumPunctuator,
    WeakBracketClose,
    StrongPunctuator,
    OpeningBrace,
    DeclOrStmtKeyword,
    ClosingBrace,
    OpeningPoundIf,
    ClosingPoundIf,
}

impl TokenPrecedence {
    fn should_skip_over_newlines(self) -> bool {
        self >= Self::WeakBracketClose
    }

    const fn non_keyword(kind: TokenKind) -> Self {
        match kind {
            TokenKind::Unknown => Self::UnknownToken,
            TokenKind::FloatLiteral
            | TokenKind::IntegerLiteral
            | TokenKind::PoundAvailable
            | TokenKind::PoundSourceLocation
            | TokenKind::PoundUnavailable
            | TokenKind::DollarIdentifier
            | TokenKind::Identifier
            | TokenKind::ColonColon
            | TokenKind::Wildcard
            | TokenKind::Pound
            | TokenKind::StringSegment
            | TokenKind::RegexLiteralPattern
            | TokenKind::Shebang => Self::IdentifierLike,
            TokenKind::PostfixOperator
            | TokenKind::PrefixOperator
            | TokenKind::BinaryOperator
            | TokenKind::Keyword => Self::ExprKeyword,
            TokenKind::LeftParen
            | TokenKind::LeftSquare
            | TokenKind::LeftAngle
            | TokenKind::MultilineStringQuote
            | TokenKind::RawStringPoundDelimiter
            | TokenKind::SingleQuote
            | TokenKind::StringQuote
            | TokenKind::RegexSlash
            | TokenKind::RegexPoundDelimiter => Self::WeakBracketed,
            TokenKind::InfixQuestionMark
            | TokenKind::Period
            | TokenKind::PostfixQuestionMark
            | TokenKind::ExclamationMark
            | TokenKind::Backslash
            | TokenKind::Backtick
            | TokenKind::Ellipsis
            | TokenKind::Equal
            | TokenKind::PrefixAmpersand => Self::WeakPunctuator,
            TokenKind::AtSign | TokenKind::Colon | TokenKind::Comma => Self::MediumPunctuator,
            TokenKind::RightAngle | TokenKind::RightParen | TokenKind::RightSquare => {
                Self::WeakBracketClose
            }
            TokenKind::LeftBrace => Self::OpeningBrace,
            TokenKind::PoundElseif | TokenKind::PoundElse | TokenKind::PoundIf => {
                Self::OpeningPoundIf
            }
            TokenKind::Semicolon | TokenKind::Arrow | TokenKind::EndOfFile => {
                Self::StrongPunctuator
            }
            TokenKind::RightBrace => Self::ClosingBrace,
            TokenKind::PoundEndif => Self::ClosingPoundIf,
        }
    }

    const fn keyword(keyword: Keyword) -> Self {
        match keyword {
            Keyword::CapSelf
            | Keyword::False
            | Keyword::Nil
            | Keyword::SelfKw
            | Keyword::Super
            | Keyword::True => Self::IdentifierLike,
            Keyword::Defer
            | Keyword::Do
            | Keyword::For
            | Keyword::Guard
            | Keyword::If
            | Keyword::Repeat
            | Keyword::Switch
            | Keyword::While
            | Keyword::Case
            | Keyword::Catch
            | Keyword::Default
            | Keyword::Else
            | Keyword::Break
            | Keyword::Continue
            | Keyword::Fallthrough
            | Keyword::Return
            | Keyword::Throw
            | Keyword::Then
            | Keyword::Yield
            | Keyword::In
            | Keyword::Associatedtype
            | Keyword::Class
            | Keyword::Enum
            | Keyword::Extension
            | Keyword::Protocol
            | Keyword::Struct
            | Keyword::Typealias
            | Keyword::Fileprivate
            | Keyword::Internal
            | Keyword::Private
            | Keyword::Public
            | Keyword::Static
            | Keyword::Deinit
            | Keyword::Func
            | Keyword::Init
            | Keyword::Subscript
            | Keyword::Let
            | Keyword::Var
            | Keyword::Operator
            | Keyword::Precedencegroup
            | Keyword::Inout
            | Keyword::Import => Self::DeclOrStmtKeyword,
            _ => Self::ExprKeyword,
        }
    }

    fn of(lexeme: &Lexeme<'_>) -> Self {
        match lexeme.keyword {
            Some(keyword) if lexeme.kind == TokenKind::Keyword => Self::keyword(keyword),
            _ => Self::non_keyword(lexeme.kind),
        }
    }
}

const fn closing_token_kind(lexeme: &Lexeme<'_>) -> Option<TokenKind> {
    match lexeme.kind {
        TokenKind::LeftParen => Some(TokenKind::RightParen),
        TokenKind::LeftSquare => Some(TokenKind::RightSquare),
        TokenKind::LeftAngle => Some(TokenKind::RightAngle),
        TokenKind::LeftBrace => Some(TokenKind::RightBrace),
        TokenKind::MultilineStringQuote
        | TokenKind::RawStringPoundDelimiter
        | TokenKind::SingleQuote
        | TokenKind::StringQuote
        | TokenKind::RegexSlash
        | TokenKind::RegexPoundDelimiter => Some(lexeme.kind),
        TokenKind::PoundIf | TokenKind::PoundElse | TokenKind::PoundElseif => {
            Some(TokenKind::PoundEndif)
        }
        _ => None,
    }
}

impl Look<'_> {
    pub(super) fn consume_to(&mut self, kind: TokenKind) {
        let mut lookahead = self.lookahead();
        if lookahead.can_recover_to(kind, TokenPrecedence::non_keyword(kind)) {
            lookahead.skip_token();
            *self = Self {
                tokens_consumed: self.tokens_consumed + lookahead.tokens_consumed,
                ..lookahead
            };
        }
    }

    pub(super) fn can_recover_past_tokens(
        &self,
        set: impl SpecSet,
        precedence: TokenPrecedence,
    ) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.can_recover_to(set, precedence) && lookahead.tokens_consumed > 0
    }

    pub(super) fn can_recover_past_tokens_on_same_line(
        &self,
        spec: TokenSpec,
        precedence: TokenPrecedence,
    ) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.can_recover_to_impl(spec.on_same_line(), precedence, false, 1)
            && lookahead.tokens_consumed > 0
    }

    fn can_recover_to(&mut self, set: impl SpecSet, precedence: TokenPrecedence) -> bool {
        self.can_recover_to_impl(set, precedence, precedence.should_skip_over_newlines(), 1)
    }

    fn can_recover_to_impl(
        &mut self,
        set: impl SpecSet,
        precedence: TokenPrecedence,
        skip_over_newlines: bool,
        recursion_depth: usize,
    ) -> bool {
        if recursion_depth > MAXIMUM_RECURSION_DEPTH {
            return false;
        }
        while !self.at(TokenKind::EndOfFile) {
            if !skip_over_newlines && self.at_start_of_line() {
                break;
            }
            if self.at(set) {
                return true;
            }
            if TokenPrecedence::of(&self.current) >= precedence {
                break;
            }
            match closing_token_kind(&self.current) {
                Some(closing) => self.skip_bracketed(closing, recursion_depth),
                None => self.skip_token(),
            }
        }
        false
    }

    fn skip_bracketed(&mut self, closing: TokenKind, recursion_depth: usize) {
        if let Some(count) = self.tokens_to_close_at_same_line(closing) {
            for _ in 0..count {
                self.skip_token();
            }
            return;
        }
        self.skip_token();
        let precedence = TokenPrecedence::non_keyword(closing);
        if self.can_recover_to_impl(
            closing,
            precedence,
            precedence.should_skip_over_newlines(),
            recursion_depth + 1,
        ) {
            self.skip_token();
        }
    }

    fn tokens_to_close_at_same_line(&self, closing: TokenKind) -> Option<usize> {
        let mut lookahead = self.lookahead();
        while !lookahead.at(TokenKind::EndOfFile) && !lookahead.at_start_of_line() {
            let found = lookahead.at(closing);
            lookahead.skip_token();
            if found {
                return Some(lookahead.tokens_consumed);
            }
        }
        None
    }
}
