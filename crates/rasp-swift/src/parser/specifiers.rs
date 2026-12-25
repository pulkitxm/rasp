use super::recovery::TokenPrecedence;
use super::{Look, PResult, Parser, SpecSet, TokenSpec};
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const ANY_ASYNC_SPECIFIER: (Keyword, Keyword) = (Keyword::Async, Keyword::Reasync);
const ANY_THROWS_SPECIFIER: (Keyword, Keyword) = (Keyword::Throws, Keyword::Rethrows);

#[derive(Clone, Copy)]
struct EffectSpecifiers;

impl SpecSet for EffectSpecifiers {
    fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
        let on_same_line = |keyword| TokenSpec::from(keyword).on_same_line();
        (
            ANY_ASYNC_SPECIFIER,
            ANY_THROWS_SPECIFIER,
            [Keyword::Await, Keyword::Try, Keyword::Throw].map(on_same_line),
        )
            .find(lexeme)
    }
}

impl Look<'_> {
    fn must_recover_to_specifier(&self, specifiers: &[Keyword]) -> bool {
        self.can_recover_past_tokens(specifiers, TokenPrecedence::ExprKeyword)
    }
}

impl<'a> Parser<'a> {
    pub(super) fn parse_throws_clause(&mut self, throws_keyword: Raw<'a>) -> PResult<Raw<'a>> {
        let Some(left_paren) = self.consume_if(TokenKind::LeftParen) else {
            return Ok(self.layout(
                SyntaxKind::ThrowsClause,
                &[Some(throws_keyword), None, None, None],
            ));
        };
        let thrown_type = self.parse_type()?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end throws clause")?;
        Ok(self.layout(
            SyntaxKind::ThrowsClause,
            &[
                Some(throws_keyword),
                Some(left_paren),
                Some(thrown_type),
                Some(right_paren),
            ],
        ))
    }

    fn check_no_misplaced_effect_specifiers(&self) -> PResult<()> {
        if self.at(EffectSpecifiers) {
            return self.error(format!("unexpected '{}'", self.current.text()));
        }
        Ok(())
    }

    fn consume_specifier(&mut self, specifiers: &[Keyword]) -> PResult<Option<Raw<'a>>> {
        if self.must_recover_to_specifier(specifiers) {
            return self.error("unexpected code before effect specifier");
        }
        Ok(self.consume_if(specifiers))
    }

    fn parse_effect_specifiers(
        &mut self,
        kind: SyntaxKind,
        async_specifiers: &[Keyword],
        throws_specifiers: &[Keyword],
    ) -> PResult<Option<Raw<'a>>> {
        let async_specifier = self.consume_specifier(async_specifiers)?;
        let throws_clause = match self.consume_specifier(throws_specifiers)? {
            Some(throws_specifier) => Some(self.parse_throws_clause(throws_specifier)?),
            None => None,
        };
        self.check_no_misplaced_effect_specifiers()?;
        if async_specifier.is_none() && throws_clause.is_none() {
            return Ok(None);
        }
        Ok(Some(self.layout(kind, &[async_specifier, throws_clause])))
    }

    pub(super) fn parse_type_effect_specifiers(&mut self) -> PResult<Option<Raw<'a>>> {
        self.parse_effect_specifiers(
            SyntaxKind::TypeEffectSpecifiers,
            &[Keyword::Async],
            &[Keyword::Throws],
        )
    }

    pub(super) fn parse_function_effect_specifiers(&mut self) -> PResult<Option<Raw<'a>>> {
        self.parse_effect_specifiers(
            SyntaxKind::FunctionEffectSpecifiers,
            &[Keyword::Async, Keyword::Reasync],
            &[Keyword::Rethrows, Keyword::Throws],
        )
    }

    pub(super) fn parse_accessor_effect_specifiers(&mut self) -> PResult<Option<Raw<'a>>> {
        self.parse_effect_specifiers(
            SyntaxKind::AccessorEffectSpecifiers,
            &[Keyword::Async],
            &[Keyword::Throws],
        )
    }

    pub(super) fn parse_deinit_effect_specifiers(&mut self) -> PResult<Option<Raw<'a>>> {
        let async_specifier = self.consume_if(Keyword::Async);
        self.check_no_misplaced_effect_specifiers()?;
        Ok(async_specifier.map(|async_specifier| {
            self.layout(
                SyntaxKind::DeinitializerEffectSpecifiers,
                &[Some(async_specifier)],
            )
        }))
    }

    pub(super) fn parse_optional_function_return_clause(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at(TokenKind::Arrow) {
            return self.parse_function_return_clause(true).map(Some);
        }
        if self.can_recover_past_tokens(TokenKind::Arrow, TokenPrecedence::ExprKeyword) {
            return self.error("unexpected code before '->'");
        }
        Ok(None)
    }

    pub(super) fn parse_function_return_clause(
        &mut self,
        allow_named_opaque_result_type: bool,
    ) -> PResult<Raw<'a>> {
        let arrow = self.expect(TokenKind::Arrow, "'->'")?;
        self.check_no_misplaced_effect_specifiers()?;
        let return_type = if allow_named_opaque_result_type {
            self.parse_result_type()
        } else {
            self.parse_type()
        }?;
        self.check_no_misplaced_effect_specifiers()?;
        Ok(self.layout(SyntaxKind::ReturnClause, &[Some(arrow), Some(return_type)]))
    }
}
