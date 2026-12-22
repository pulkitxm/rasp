use super::look::{Look, LoopProgress};
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

pub(super) const OPERATORS: [TokenKind; 3] = [
    TokenKind::BinaryOperator,
    TokenKind::PostfixOperator,
    TokenKind::PrefixOperator,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DeclNameOptions(u8);

impl DeclNameOptions {
    pub(super) const OPERATORS: Self = Self(1);
    pub(super) const KEYWORDS: Self = Self(1 << 1);
    pub(super) const KEYWORDS_USING_SPECIAL_NAMES: Self = Self(Self::KEYWORDS.0 | 1 << 2);
    pub(super) const COMPOUND_NAMES: Self = Self(1 << 4);
    pub(super) const ZERO_ARG_COMPOUND_NAMES: Self = Self(Self::COMPOUND_NAMES.0 | 1 << 5);

    pub(super) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for DeclNameOptions {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl<'a> Look<'a> {
    pub(super) fn is_at_module_selector(&self) -> bool {
        if !self.peek_at(TokenKind::ColonColon) {
            return self.at(TokenKind::ColonColon);
        }
        self.at([TokenKind::Identifier, TokenKind::Wildcard])
            || self.at([
                Keyword::CapAny,
                Keyword::SelfKw,
                Keyword::CapSelf,
                Keyword::Super,
            ])
    }

    pub(super) fn unless_peek_module_selector<T>(
        &self,
        operation: impl FnOnce(&Self) -> Option<T>,
    ) -> Option<T> {
        let mut lookahead = self.lookahead();
        lookahead.skip_single();
        if lookahead.is_at_module_selector() {
            return None;
        }
        operation(self)
    }

    pub(super) fn consume_module_selector_tokens_if_present(&mut self) -> bool {
        if !self.is_at_module_selector() {
            return false;
        }
        self.consume_module_selector_tokens();
        while !self.at_start_of_line() && self.is_at_module_selector() {
            self.consume_module_selector_tokens();
        }
        true
    }

    fn consume_module_selector_tokens(&mut self) {
        if !self.at(TokenKind::ColonColon) {
            self.skip_token();
        }
        self.skip_token();
    }

    fn can_parse_base_type_for_qualified_decl_name(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.can_parse_type_identifier(false) && lookahead.at_prefix(".")
    }

    fn can_parse_argument_label_list(&self) -> bool {
        let mut lookahead = self.lookahead();
        if !lookahead.skip_if(TokenKind::LeftParen) {
            return false;
        }
        let mut progress = LoopProgress::default();
        while !lookahead.at([TokenKind::EndOfFile, TokenKind::RightParen])
            && lookahead.has_progressed(&mut progress)
        {
            if !lookahead.at_argument_label(false) || !lookahead.peek_at(TokenKind::Colon) {
                return false;
            }
            lookahead.skip_token();
            lookahead.skip_token();
        }
        lookahead.at(TokenKind::RightParen)
    }
}

impl<'a> Parser<'a> {
    pub(super) fn parse_any_identifier(&mut self) -> PResult<Raw<'a>> {
        if let Some(token) = self.consume_if(TokenKind::Identifier) {
            return Ok(token);
        }
        self.expect(OPERATORS, "identifier")
    }

    pub(super) fn parse_argument_label(&mut self) -> PResult<Raw<'a>> {
        if !self.at_argument_label(false) {
            return self.expected("identifier");
        }
        if let Some(wildcard) = self.consume_if(TokenKind::Wildcard) {
            return Ok(wildcard);
        }
        Ok(self.consume_any_token_as(TokenKind::Identifier))
    }

    pub(super) fn parse_module_selector_if_present(&mut self) -> PResult<Option<Raw<'a>>> {
        if !self.is_at_module_selector() {
            return Ok(None);
        }
        let module_name = self.expect(TokenKind::Identifier, "module name in module selector")?;
        let colon_colon = self.expect(TokenKind::ColonColon, "'::'")?;
        if self.at_start_of_line() {
            return self.expected("name after module selector on the same line");
        }
        if self.is_at_module_selector() {
            return self.error("a module selector cannot follow another module selector");
        }
        Ok(Some(self.layout(
            SyntaxKind::ModuleSelector,
            &[Some(module_name), Some(colon_colon)],
        )))
    }

    pub(super) fn parse_decl_reference_expr(&mut self, flags: DeclNameOptions) -> PResult<Raw<'a>> {
        let module_selector = self.parse_module_selector_if_present()?;
        let base_name = self.parse_decl_reference_base(flags, module_selector.is_some())?;
        let argument_names = self.parse_arg_label_list(flags)?;
        Ok(self.layout(
            SyntaxKind::DeclReferenceExpr,
            &[module_selector, Some(base_name), argument_names],
        ))
    }

    fn parse_decl_reference_base(
        &mut self,
        flags: DeclNameOptions,
        has_module_selector: bool,
    ) -> PResult<Raw<'a>> {
        if let Some(token) = self.consume_if((TokenKind::Identifier, Keyword::Init)) {
            return Ok(token);
        }
        if !has_module_selector
            && let Some(token) = self.consume_if([Keyword::SelfKw, Keyword::CapSelf])
        {
            return Ok(token);
        }
        if flags.contains(DeclNameOptions::OPERATORS) && self.at(OPERATORS) {
            return Ok(self.consume_any_token_as(TokenKind::BinaryOperator));
        }
        if flags.contains(DeclNameOptions::KEYWORDS_USING_SPECIAL_NAMES)
            && let Some(token) = self.consume_if([Keyword::Deinit, Keyword::Subscript])
        {
            return Ok(token);
        }
        if (flags.contains(DeclNameOptions::KEYWORDS) || has_module_selector)
            && self.current.is_lexer_classified_keyword()
        {
            return Ok(self.consume_any_token_as(TokenKind::Identifier));
        }
        self.expected("name")
    }

    pub(super) fn parse_arg_label_list(
        &mut self,
        flags: DeclNameOptions,
    ) -> PResult<Option<Raw<'a>>> {
        if !flags.contains(DeclNameOptions::COMPOUND_NAMES)
            || !self.at(TokenSpec::from(TokenKind::LeftParen).on_same_line())
        {
            return Ok(None);
        }
        let next_is_right_paren = flags.contains(DeclNameOptions::ZERO_ARG_COMPOUND_NAMES)
            && self.peek_at(TokenKind::RightParen);
        let next_is_label = self.peek().is_argument_label(false) || self.peek_at(TokenKind::Colon);
        if !(next_is_right_paren || next_is_label) || !self.can_parse_argument_label_list() {
            return Ok(None);
        }
        self.parse_present_argument_label_list().map(Some)
    }

    fn parse_present_argument_label_list(&mut self) -> PResult<Raw<'a>> {
        let left_paren = self.expect(TokenKind::LeftParen, "'('")?;
        let mut elements = Vec::new();
        while !self.at([TokenKind::EndOfFile, TokenKind::RightParen]) {
            let name = self.consume_any_token();
            let colon = self.expect(TokenKind::Colon, "':'")?;
            elements.push(self.layout(SyntaxKind::DeclNameArgument, &[Some(name), Some(colon)]));
        }
        let right_paren = self.expect(TokenKind::RightParen, "')'")?;
        let arguments = self.collection(SyntaxKind::DeclNameArgumentList, &elements);
        Ok(self.layout(
            SyntaxKind::DeclNameArguments,
            &[Some(left_paren), Some(arguments), Some(right_paren)],
        ))
    }

    pub(super) fn parse_qualified_declaration_name(&mut self) -> PResult<Raw<'a>> {
        let base = if self.can_parse_base_type_for_qualified_decl_name() {
            let base_type = self.parse_qualified_type_identifier()?;
            let base = self.layout(SyntaxKind::TypeExpr, &[Some(base_type)]);
            Some((base, self.expect_prefix(".", TokenKind::Period)?))
        } else {
            None
        };
        let decl_name = self.parse_decl_reference_expr(
            DeclNameOptions::ZERO_ARG_COMPOUND_NAMES
                | DeclNameOptions::KEYWORDS_USING_SPECIAL_NAMES
                | DeclNameOptions::OPERATORS,
        )?;
        Ok(match base {
            Some((base, period)) => self.layout(
                SyntaxKind::MemberAccessExpr,
                &[Some(base), Some(period), Some(decl_name)],
            ),
            None => decl_name,
        })
    }

    pub(super) fn parse_qualified_type_identifier(&mut self) -> PResult<Raw<'a>> {
        let is_any = self.at(Keyword::CapAny) && !self.is_at_module_selector();
        let mut result = self.parse_type_identifier()?;
        if is_any {
            return Ok(result);
        }
        while self.has_another_type_member()
            && let Some(period) = self.consume_if(TokenKind::Period)
        {
            result = self.parse_member_type(result, period)?;
        }
        Ok(result)
    }

    fn has_another_type_member(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.skip_if_prefix(".") && lookahead.can_parse_base_type_for_qualified_decl_name()
    }
}
