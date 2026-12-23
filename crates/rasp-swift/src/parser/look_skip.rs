use super::MAXIMUM_RECURSION;
use super::look::{Look, LoopProgress, is_contextual_punctuator};
use super::spec::SpecSet;
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, TokenKind};

pub(super) const TYPE_ATTRIBUTES: [Keyword; 15] = [
    Keyword::ULocal,
    Keyword::UNoMetadata,
    Keyword::UOpaqueReturnTypeOf,
    Keyword::Async,
    Keyword::Autoclosure,
    Keyword::Convention,
    Keyword::Differentiable,
    Keyword::Escaping,
    Keyword::NoDerivative,
    Keyword::Noescape,
    Keyword::Preconcurrency,
    Keyword::Sendable,
    Keyword::Retroactive,
    Keyword::Unchecked,
    Keyword::Isolated,
];

#[derive(Clone, Copy, Debug)]
enum SkippingState {
    Single,
    AfterSingle(TokenKind),
    Until(TokenKind, TokenKind),
}

impl<'a> Look<'a> {
    pub(super) fn skip_any_sequence(&mut self, set: impl SpecSet) -> usize {
        let mut count = 0;
        while self.skip_if(set) {
            count += 1;
        }
        count
    }

    pub(super) fn consume_any_attribute(&mut self) {
        self.skip_token();
        let name_had_space = self.current.trailing_len > 0;
        if let Some(attribute) = self.find(TYPE_ATTRIBUTES) {
            self.skip_token();
            let may_have_argument = matches!(
                attribute.keyword,
                Some(Keyword::Convention | Keyword::Isolated | Keyword::Differentiable)
            );
            if may_have_argument && self.at_attribute_or_specifier_argument(name_had_space) {
                self.skip_single();
            }
            return;
        }
        if self.at(super::attributes::DECLARATION_ATTRIBUTES_WITH_SPECIAL_SYNTAX) {
            self.skip_token();
            if self.at_attribute_or_specifier_argument(name_had_space) {
                self.skip_single();
            }
            return;
        }
        self.can_parse_custom_attribute();
    }

    pub(super) fn consume_attribute_list(&mut self) -> bool {
        if !self.at(TokenKind::AtSign) {
            return false;
        }
        let mut progress = LoopProgress::default();
        while self.at(TokenKind::AtSign) && self.has_progressed(&mut progress) {
            self.consume_any_attribute();
        }
        true
    }

    pub(super) fn consume_if_config_of_attributes(&mut self) -> bool {
        if self.recursion == MAXIMUM_RECURSION {
            return false;
        }
        self.recursion += 1;
        let is_consumed = self.consume_if_config_of_attributes_inside();
        self.recursion -= 1;
        is_consumed
    }

    fn consume_if_config_of_attributes_inside(&mut self) -> bool {
        let mut did_see_any_attributes = false;
        let mut progress = LoopProgress::default();
        loop {
            self.skip_token();
            self.skip_until_end_of_line();
            did_see_any_attributes |= self.consume_attributes_and_if_configs();
            if !(self.at([TokenKind::PoundElseif, TokenKind::PoundElse])
                && self.has_progressed(&mut progress))
            {
                break;
            }
        }
        did_see_any_attributes && self.at_start_of_line() && self.skip_if(TokenKind::PoundEndif)
    }

    fn consume_attributes_and_if_configs(&mut self) -> bool {
        let mut did_see_any_attributes = false;
        let mut progress = LoopProgress::default();
        while self.has_progressed(&mut progress) {
            match self.current.kind {
                TokenKind::AtSign => did_see_any_attributes |= self.consume_attribute_list(),
                TokenKind::PoundIf => {
                    did_see_any_attributes |= self.consume_if_config_of_attributes();
                }
                _ => break,
            }
        }
        did_see_any_attributes
    }

    pub(super) fn at_if_config_of_attributes(&self) -> bool {
        self.at(TokenKind::PoundIf) && self.lookahead().consume_if_config_of_attributes()
    }

    pub(super) fn at_start_of_get_set_accessor(&self) -> bool {
        const OBSERVERS_AND_INIT: [Keyword; 3] = [Keyword::DidSet, Keyword::WillSet, Keyword::Init];
        if self.peek_at(OBSERVERS_AND_INIT) {
            return true;
        }
        if !self.peek_at(TokenKind::AtSign) {
            return false;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        if lookahead.peek_at(TokenKind::Identifier) && lookahead.peek().text() == "_accessorBlock" {
            return true;
        }
        while lookahead.skip_if(TokenKind::AtSign) {
            if !lookahead.skip_if(TokenKind::Identifier) {
                return false;
            }
            if lookahead.at(TokenKind::LeftParen) {
                lookahead.skip_single();
            }
        }
        lookahead.at(OBSERVERS_AND_INIT)
    }

    pub(super) fn skip_until(&mut self, first: TokenKind, second: TokenKind) {
        self.skip(SkippingState::Until(first, second));
    }

    pub(super) fn skip_until_end_of_line(&mut self) {
        while !self.at(TokenKind::EndOfFile) && !self.at_start_of_line() {
            self.skip_single();
        }
    }

    pub(super) fn skip_single(&mut self) {
        self.skip(SkippingState::Single);
    }

    fn skip(&mut self, initial_state: SkippingState) {
        let mut stack = vec![initial_state];
        while let Some(state) = stack.pop() {
            match state {
                SkippingState::Single => self.start_skip_single(&mut stack),
                SkippingState::AfterSingle(start) => {
                    let closing = match start {
                        TokenKind::LeftParen => TokenKind::RightParen,
                        TokenKind::LeftBrace => TokenKind::RightBrace,
                        TokenKind::LeftSquare => TokenKind::RightSquare,
                        _ => return,
                    };
                    self.skip_if(closing);
                }
                SkippingState::Until(first, second) => {
                    if !self.at([
                        TokenKind::EndOfFile,
                        first,
                        second,
                        TokenKind::PoundEndif,
                        TokenKind::PoundElse,
                        TokenKind::PoundElseif,
                    ]) {
                        stack.push(state);
                        stack.push(SkippingState::Single);
                    }
                }
            }
        }
    }

    fn start_skip_single(&mut self, stack: &mut Vec<SkippingState>) {
        let start = self.current.kind;
        let (first, second) = match start {
            TokenKind::LeftParen => (TokenKind::RightParen, TokenKind::RightBrace),
            TokenKind::LeftBrace => (TokenKind::RightBrace, TokenKind::RightBrace),
            TokenKind::LeftSquare => (TokenKind::RightSquare, TokenKind::RightSquare),
            TokenKind::PoundIf | TokenKind::PoundElse | TokenKind::PoundElseif => {
                (TokenKind::PoundElse, TokenKind::PoundElseif)
            }
            _ => {
                self.skip_token();
                return;
            }
        };
        self.skip_token();
        stack.push(SkippingState::AfterSingle(start));
        stack.push(SkippingState::Until(first, second));
    }

    pub(super) fn can_have_parameter_specifier(&self) -> bool {
        let lexeme = self.peek();
        match lexeme.kind {
            TokenKind::AtSign
            | TokenKind::LeftParen
            | TokenKind::Identifier
            | TokenKind::LeftSquare
            | TokenKind::Wildcard => true,
            TokenKind::Keyword => matches!(
                lexeme.keyword,
                Some(
                    Keyword::Inout
                        | Keyword::CapAny
                        | Keyword::CapSelf
                        | Keyword::Var
                        | Keyword::Let
                )
            ),
            TokenKind::PrefixOperator => is_contextual_punctuator(lexeme, "~"),
            _ => false,
        }
    }

    pub(super) fn at_argument_label(&self, allow_dollar_identifier: bool) -> bool {
        self.current.is_argument_label(allow_dollar_identifier)
    }
}

impl Lexeme<'_> {
    pub(super) fn is_argument_label(&self, allow_dollar_identifier: bool) -> bool {
        match self.kind {
            TokenKind::Identifier | TokenKind::Wildcard => true,
            TokenKind::DollarIdentifier => allow_dollar_identifier,
            TokenKind::Keyword if self.keyword == Some(Keyword::Inout) => false,
            _ => self.is_lexer_classified_keyword(),
        }
    }
}
