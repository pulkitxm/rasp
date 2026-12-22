use super::declarations::{DeclAttributes, DeclarationParseContext};
use super::expressions::ExprFlavor;
use super::look::LoopProgress;
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const ACCESSOR_SPECIFIERS: [Keyword; 15] = [
    Keyword::Get,
    Keyword::Set,
    Keyword::DidSet,
    Keyword::WillSet,
    Keyword::UnsafeAddress,
    Keyword::AddressWithOwner,
    Keyword::AddressWithNativeOwner,
    Keyword::UnsafeMutableAddress,
    Keyword::MutableAddressWithOwner,
    Keyword::MutableAddressWithNativeOwner,
    Keyword::URead,
    Keyword::UModify,
    Keyword::Init,
    Keyword::Borrow,
    Keyword::Mutate,
];

const ACCESSOR_MODIFIERS: [Keyword; 6] = [
    Keyword::UuConsuming,
    Keyword::Consuming,
    Keyword::Borrowing,
    Keyword::Mutating,
    Keyword::Nonmutating,
    Keyword::Yielding,
];

const ACCESSORS_WITH_PARAMETER: [Keyword; 4] = [
    Keyword::Set,
    Keyword::WillSet,
    Keyword::DidSet,
    Keyword::Init,
];

struct AccessorIntroducer<'a> {
    attributes: Raw<'a>,
    modifiers: Raw<'a>,
    kind: Keyword,
    token: Raw<'a>,
}

impl<'a> Parser<'a> {
    pub(super) fn parse_binding_declaration(
        &mut self,
        attrs: DeclAttributes<'a>,
        context: DeclarationParseContext,
    ) -> PResult<Raw<'a>> {
        let binding_specifier = self.consume_keyword();
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let (binding, has_trailing_comma) = self.parse_pattern_binding(context)?;
            elements.push(binding);
            if !has_trailing_comma || !self.has_progressed(&mut progress) {
                break;
            }
        }
        let bindings = self.collection(SyntaxKind::PatternBindingList, &elements);
        Ok(self.layout(
            SyntaxKind::VariableDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(binding_specifier),
                Some(bindings),
            ],
        ))
    }

    fn parse_pattern_binding(
        &mut self,
        context: DeclarationParseContext,
    ) -> PResult<(Raw<'a>, bool)> {
        let (pattern, type_annotation) = self.parse_typed_pattern(true)?;
        let initializer = self.parse_optional_initializer_clause(ExprFlavor::Basic)?;
        if initializer.is_none()
            && !self.at_start_of_line()
            && !self.at(TokenKind::LeftBrace)
            && self.at_start_of_expression()
        {
            return self.expected("'=' in variable");
        }
        let accessor_block = self.parse_binding_accessors(context, initializer.is_some())?;
        let trailing_comma = self.consume_if(TokenKind::Comma);
        let binding = self.layout(
            SyntaxKind::PatternBinding,
            &[
                Some(pattern),
                type_annotation,
                initializer,
                accessor_block,
                trailing_comma,
            ],
        );
        Ok((binding, trailing_comma.is_some()))
    }

    fn parse_binding_accessors(
        &mut self,
        context: DeclarationParseContext,
        has_initializer: bool,
    ) -> PResult<Option<Raw<'a>>> {
        if self.at(TokenKind::LeftBrace)
            && (!has_initializer || !self.at_start_of_line() || self.at_start_of_get_set_accessor())
        {
            return self.parse_accessor_block().map(Some);
        }
        if context.requires_decl() && !self.at(Keyword::Init) {
            self.check_no_accessor_without_brace()?;
        }
        Ok(None)
    }

    fn check_no_accessor_without_brace(&self) -> PResult<()> {
        if self.at(ACCESSOR_SPECIFIERS) {
            return self.expected("'{' in accessor block");
        }
        Ok(())
    }

    pub(super) fn parse_optional_subscript_accessors(&mut self) -> PResult<Option<Raw<'a>>> {
        self.check_no_accessor_without_brace()?;
        if self.at(TokenKind::LeftBrace) {
            return self.parse_accessor_block().map(Some);
        }
        Ok(None)
    }

    fn parse_accessor_modifier_list(&mut self, count: usize) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        for _ in 0..count {
            let name = self.expect(ACCESSOR_MODIFIERS, "accessor modifier")?;
            elements.push(self.decl_modifier(name, None));
        }
        Ok(self.collection(SyntaxKind::DeclModifierList, &elements))
    }

    fn parse_accessor_introducer(&mut self) -> PResult<Option<AccessorIntroducer<'a>>> {
        let mut lookahead = self.lookahead();
        lookahead.consume_attribute_list();
        let modifier_count = lookahead.skip_any_sequence(ACCESSOR_MODIFIERS);
        let specifier = lookahead.find(ACCESSOR_SPECIFIERS);
        let Some(kind) = specifier.and_then(|spec| spec.keyword) else {
            return Ok(None);
        };
        let attributes = self.parse_attribute_list()?;
        let modifiers = self.parse_accessor_modifier_list(modifier_count)?;
        let token = self.expect(kind, "accessor specifier")?;
        Ok(Some(AccessorIntroducer {
            attributes,
            modifiers,
            kind,
            token,
        }))
    }

    fn parse_accessor_decl(&mut self, introducer: &AccessorIntroducer<'a>) -> PResult<Raw<'a>> {
        let parameters = if ACCESSORS_WITH_PARAMETER.contains(&introducer.kind) {
            self.parse_optional_accessor_parameters()?
        } else {
            None
        };
        let effect_specifiers = self.parse_accessor_effect_specifiers()?;
        let body = self.parse_optional_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::AccessorDecl,
            &[
                Some(introducer.attributes),
                Some(introducer.modifiers),
                Some(introducer.token),
                parameters,
                effect_specifiers,
                body,
            ],
        ))
    }

    fn parse_optional_accessor_parameters(&mut self) -> PResult<Option<Raw<'a>>> {
        let Some(left_paren) = self.consume_if(TokenKind::LeftParen) else {
            return Ok(None);
        };
        let name = self.expect_identifier(false, false)?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end accessor")?;
        Ok(Some(self.layout(
            SyntaxKind::AccessorParameters,
            &[Some(left_paren), Some(name), Some(right_paren)],
        )))
    }

    fn parse_accessor_list(&mut self) -> PResult<Option<Raw<'a>>> {
        let mut elements = Vec::new();
        while !self.at([TokenKind::EndOfFile, TokenKind::RightBrace]) {
            let Some(introducer) = self.parse_accessor_introducer()? else {
                break;
            };
            elements.push(self.parse_accessor_decl(&introducer)?);
        }
        if elements.is_empty() {
            return Ok(None);
        }
        Ok(Some(
            self.collection(SyntaxKind::AccessorDeclList, &elements),
        ))
    }

    fn parse_accessor_block(&mut self) -> PResult<Raw<'a>> {
        let left_brace = self.expect(TokenKind::LeftBrace, "'{' in accessor block")?;
        let accessors = match self.parse_accessor_list()? {
            Some(accessors) => accessors,
            None => {
                self.parse_code_block_item_list(true, |parser| parser.at_end_of_code_block())?
            }
        };
        let right_brace = self.expect(TokenKind::RightBrace, "'}' to end accessor block")?;
        Ok(self.layout(
            SyntaxKind::AccessorBlock,
            &[Some(left_brace), Some(accessors), Some(right_brace)],
        ))
    }
}
