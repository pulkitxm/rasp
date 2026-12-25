use super::MAXIMUM_RECURSION;
use super::TokenSpec;
use super::look::{Look, LoopProgress};
use super::parameters::SIMPLE_TYPE_SPECIFIERS;
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, TokenKind};

impl<'a> Look<'a> {
    pub(super) fn can_parse_type(&mut self) -> bool {
        self.skip_if(Keyword::Repeat);
        if !self.can_parse_type_scalar() {
            return false;
        }
        self.skip_variadic_ellipsis();
        true
    }

    pub(super) fn can_parse_value_generic_argument(&mut self) -> bool {
        self.can_parse_integer_literal()
    }

    fn can_parse_type_attribute_list(&mut self) -> bool {
        while self.can_have_parameter_specifier() {
            if self.skip_if(SIMPLE_TYPE_SPECIFIERS) {
                continue;
            }
            let can_parse_specifier = match self
                .find([Keyword::Nonisolated, Keyword::DependsOn])
                .and_then(|specifier| specifier.keyword)
            {
                Some(Keyword::Nonisolated) => self.can_parse_nonisolated_specifier(),
                Some(_) => self.can_parse_depends_on_specifier(),
                None => break,
            };
            if !can_parse_specifier {
                return false;
            }
        }
        self.consume_attribute_list();
        true
    }

    fn can_parse_nonisolated_specifier(&mut self) -> bool {
        let left_paren = TokenSpec::from(TokenKind::LeftParen).on_same_line();
        self.skip_token();
        if !self.at(left_paren) {
            return true;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        if !lookahead.skip_if(TokenSpec::from(Keyword::Nonsending).on_same_line())
            || !lookahead.at(TokenSpec::from(TokenKind::RightParen).on_same_line())
        {
            return false;
        }
        self.skip_single();
        true
    }

    fn can_parse_depends_on_specifier(&mut self) -> bool {
        let name_had_space = self.current.trailing_len > 0;
        self.skip_token();
        if !self.at_attribute_or_specifier_argument(name_had_space) {
            return false;
        }
        self.skip_single();
        true
    }

    pub(super) fn can_parse_type_scalar(&mut self) -> bool {
        if self.recursion == MAXIMUM_RECURSION {
            return false;
        }
        self.recursion += 1;
        let can_parse = self.can_parse_type_scalar_inside();
        self.recursion -= 1;
        can_parse
    }

    fn can_parse_type_scalar_inside(&mut self) -> bool {
        if !self.can_parse_type_attribute_list() || !self.can_parse_simple_or_composition_type() {
            return false;
        }
        if self.can_parse_function_type_arrow() {
            return self.can_parse_type();
        }
        true
    }

    pub(super) fn can_parse_simple_or_composition_type(&mut self) -> bool {
        self.skip_if([Keyword::Some, Keyword::Any, Keyword::Each]);
        if !self.can_parse_simple_type() {
            return false;
        }
        while self.at_contextual_punctuator("&") {
            self.skip_token();
            if !self.can_parse_simple_type() {
                return false;
            }
        }
        true
    }

    pub(super) fn can_parse_simple_type(&mut self) -> bool {
        if self.at(Keyword::Repeat) {
            return true;
        }
        self.can_parse_type_base() && self.can_parse_type_suffixes()
    }

    fn can_parse_type_base(&mut self) -> bool {
        if self.skip_if((Keyword::CapAny, TokenKind::Wildcard)) {
            return true;
        }
        match self.current.kind {
            TokenKind::PrefixOperator => {
                if self.current.text() != "~" {
                    return false;
                }
                self.skip_token();
                self.can_parse_type_identifier(false)
            }
            TokenKind::LeftParen => {
                self.skip_token();
                self.can_parse_tuple_body_type()
            }
            TokenKind::LeftSquare => {
                self.skip_token();
                self.can_parse_collection_type_body()
            }
            _ => {
                self.at((Keyword::CapSelf, TokenKind::Identifier))
                    && self.can_parse_type_identifier(false)
            }
        }
    }

    fn can_parse_type_suffixes(&mut self) -> bool {
        loop {
            if self.skip_if(TokenKind::Period) {
                if !self.skip_if([Keyword::CapType, Keyword::CapProtocol])
                    && !self.can_parse_type_identifier(true)
                {
                    return false;
                }
            } else if !self.skip_if([
                TokenSpec::from(TokenKind::PostfixQuestionMark).on_same_line(),
                TokenSpec::from(TokenKind::ExclamationMark).on_same_line(),
            ]) {
                return true;
            }
        }
    }

    pub(super) fn can_parse_start_of_inline_array_type_body(&mut self) -> bool {
        (self.can_parse_value_generic_argument() || self.can_parse_type_scalar())
            && self.skip_if(TokenSpec::from(Keyword::Of).on_same_line())
    }

    pub(super) fn can_parse_collection_type_body(&mut self) -> bool {
        if self.can_parse_value_generic_argument() {
            return self.can_parse_rest_of_inline_array_type_body();
        }
        if self.at(Keyword::Repeat) {
            return self.can_parse_type() && self.can_parse_rest_of_collection_type_body();
        }
        if !self.can_parse_type_scalar() {
            return false;
        }
        if self.at(TokenSpec::from(Keyword::Of).on_same_line()) {
            return self.can_parse_rest_of_inline_array_type_body();
        }
        self.skip_variadic_ellipsis();
        self.can_parse_rest_of_collection_type_body()
    }

    fn can_parse_rest_of_inline_array_type_body(&mut self) -> bool {
        self.skip_if(TokenSpec::from(Keyword::Of).on_same_line())
            && self.can_parse_generic_argument()
            && self.skip_if(TokenKind::RightSquare)
    }

    fn can_parse_rest_of_collection_type_body(&mut self) -> bool {
        if self.skip_if(TokenKind::Colon) && !self.can_parse_type() {
            return false;
        }
        self.skip_if(TokenKind::RightSquare)
    }

    fn skip_variadic_ellipsis(&mut self) {
        if self.at_contextual_punctuator("...") {
            self.skip_token();
        }
    }

    fn at_start_of_tuple_type_element(&self) -> bool {
        !self.at([TokenKind::RightParen, TokenKind::RightBrace])
            && !self.at_contextual_punctuator("...")
            && (self.at(Keyword::Inout) || !self.at_start_of_declaration(true, false))
    }

    pub(super) fn can_parse_tuple_body_type(&mut self) -> bool {
        if !self.at_start_of_tuple_type_element() {
            return self.skip_if(TokenKind::RightParen);
        }
        loop {
            if !self.can_parse_tuple_type_element() {
                return false;
            }
            if !self.skip_if(TokenKind::Comma) || self.at(TokenKind::RightParen) {
                break;
            }
        }
        self.skip_if(TokenKind::RightParen)
    }

    fn can_parse_tuple_type_element(&mut self) -> bool {
        self.skip_if(Keyword::Inout);
        if self.consume_start_of_parameter_name(false) {
            return self.can_parse_labeled_tuple_type_element();
        }
        if !self.can_parse_type() {
            return false;
        }
        self.skip_variadic_ellipsis();
        true
    }

    fn can_parse_labeled_tuple_type_element(&mut self) -> bool {
        self.skip_token();
        if self.at_argument_label(false) {
            self.skip_token();
        }
        if !self.skip_if(TokenKind::Colon) || !self.can_parse_type() {
            return false;
        }
        if self.skip_if(TokenKind::Equal) {
            self.skip_tuple_type_default_value();
        }
        true
    }

    fn skip_tuple_type_default_value(&mut self) {
        let mut progress = LoopProgress::default();
        while !self.at([
            TokenKind::EndOfFile,
            TokenKind::RightParen,
            TokenKind::RightBrace,
            TokenKind::Comma,
        ]) && !self.at_contextual_punctuator("...")
            && !self.at_start_of_declaration(true, false)
            && self.has_progressed(&mut progress)
        {
            self.skip_single();
        }
    }

    pub(super) fn can_parse_function_type_arrow(&mut self) -> bool {
        if self.skip_if(TokenKind::Arrow) {
            return true;
        }
        self.consume_effects_specifiers();
        self.skip_if(TokenKind::Arrow)
    }

    pub(super) fn can_parse_type_identifier(&mut self, allow_keyword: bool) -> bool {
        self.consume_module_selector_tokens_if_present();
        if self.skip_if(Keyword::CapAny) {
            return true;
        }
        if !self.at((TokenKind::Identifier, Keyword::CapSelf))
            && !(allow_keyword && self.current.is_lexer_classified_keyword())
        {
            return false;
        }
        self.skip_token();
        !self.at_prefix("<") || self.consume_generic_arguments()
    }

    pub(super) fn can_parse_as_generic_argument_list(&self) -> bool {
        if !self.at_prefix("<") || self.at_prefix("<>") {
            return false;
        }
        let mut lookahead = self.lookahead();
        lookahead.consume_generic_arguments()
            && is_generic_type_disambiguating_token(&lookahead.current)
    }

    pub(super) fn can_parse_integer_literal(&mut self) -> bool {
        if self.current.text() == "-" && self.peek_at(TokenKind::IntegerLiteral) {
            self.skip_token();
        }
        self.skip_if(TokenKind::IntegerLiteral)
    }

    fn can_parse_generic_argument(&mut self) -> bool {
        self.can_parse_value_generic_argument() || self.can_parse_type()
    }

    pub(super) fn consume_generic_arguments(&mut self) -> bool {
        if !self.skip_if_prefix("<") {
            return false;
        }
        if !self.at_prefix(">") {
            loop {
                if !self.can_parse_generic_argument() {
                    return false;
                }
                if !self.skip_if(TokenKind::Comma) || self.at_prefix(">") {
                    break;
                }
            }
        }
        self.skip_if_prefix(">")
    }
}

fn is_generic_type_disambiguating_token(lexeme: &Lexeme<'_>) -> bool {
    match lexeme.kind {
        TokenKind::RightParen
        | TokenKind::RightSquare
        | TokenKind::LeftBrace
        | TokenKind::RightBrace
        | TokenKind::Period
        | TokenKind::Comma
        | TokenKind::Semicolon
        | TokenKind::EndOfFile
        | TokenKind::ExclamationMark
        | TokenKind::PostfixQuestionMark
        | TokenKind::Colon => true,
        TokenKind::BinaryOperator => lexeme.text() == "&",
        TokenKind::LeftParen | TokenKind::LeftSquare => !lexeme.is_at_start_of_line,
        _ => false,
    }
}
