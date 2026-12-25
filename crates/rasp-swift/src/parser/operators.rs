use super::declarations::DeclAttributes;
use super::look::LoopProgress;
use super::{PResult, Parser, SpecSet, TokenSpec, has_trailing_trivia};
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const FIXITIES: [Keyword; 3] = [Keyword::Prefix, Keyword::Infix, Keyword::Postfix];

#[derive(Clone, Copy)]
struct OperatorLike;

impl SpecSet for OperatorLike {
    fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
        let spec = TokenSpec::from(lexeme.kind);
        match lexeme.kind {
            TokenKind::PrefixOperator | TokenKind::BinaryOperator | TokenKind::PostfixOperator => {
                Some(spec)
            }
            TokenKind::InfixQuestionMark | TokenKind::Equal | TokenKind::Arrow => {
                Some(spec.remapped(TokenKind::BinaryOperator))
            }
            TokenKind::ExclamationMark | TokenKind::PostfixQuestionMark => {
                Some(spec.remapped(TokenKind::PostfixOperator))
            }
            _ => None,
        }
    }
}

impl<'a> Parser<'a> {
    fn operator_fixity(&self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let fixity = match attrs.modifiers.children() {
            [Some(modifier)] if attrs.attributes.children().is_empty() => {
                modifier.children().first().copied().flatten()
            }
            _ => None,
        };
        fixity
            .filter(|name| {
                name.token()
                    .and_then(|token| token.keyword)
                    .is_some_and(|keyword| FIXITIES.contains(&keyword))
            })
            .map_or_else(|| self.expected("only a fixity before 'operator'"), Ok)
    }

    pub(super) fn parse_operator_declaration(
        &mut self,
        attrs: DeclAttributes<'a>,
    ) -> PResult<Raw<'a>> {
        let fixity = self.operator_fixity(attrs)?;
        let operator_keyword = self.consume_keyword();
        let name = self.expect(OperatorLike, "operator name")?;
        if !has_trailing_trivia(name)
            && self.current.leading_len == 0
            && !self.at([TokenKind::Colon, TokenKind::LeftBrace, TokenKind::EndOfFile])
        {
            return self.error("unexpected code in operator name");
        }
        let precedence_and_types = match self.consume_if(TokenKind::Colon) {
            Some(colon) => Some(self.parse_operator_precedence_and_types(colon)?),
            None => None,
        };
        if self.at(TokenKind::LeftBrace) {
            return self.error("operator should not be declared with body");
        }
        Ok(self.layout(
            SyntaxKind::OperatorDecl,
            &[
                Some(fixity),
                Some(operator_keyword),
                Some(name),
                precedence_and_types,
            ],
        ))
    }

    fn parse_operator_precedence_and_types(&mut self, colon: Raw<'a>) -> PResult<Raw<'a>> {
        let precedence_group = self.expect_identifier(true, false)?;
        let mut types = Vec::new();
        while let Some(leading_comma) = self.consume_if(TokenKind::Comma) {
            let name = self.consume_any_token();
            types.push(self.layout(
                SyntaxKind::DesignatedType,
                &[Some(leading_comma), Some(name)],
            ));
        }
        let designated_types = self.collection(SyntaxKind::DesignatedTypeList, &types);
        Ok(self.layout(
            SyntaxKind::OperatorPrecedenceAndTypes,
            &[Some(colon), Some(precedence_group), Some(designated_types)],
        ))
    }

    pub(super) fn parse_precedence_group_declaration(
        &mut self,
        attrs: DeclAttributes<'a>,
    ) -> PResult<Raw<'a>> {
        let precedencegroup_keyword = self.consume_keyword();
        let name = self.expect_identifier(true, false)?;
        let left_brace = self.expect(TokenKind::LeftBrace, "'{' in precedencegroup")?;
        let group_attributes = self.parse_precedence_group_attribute_list()?;
        let right_brace = self.expect(TokenKind::RightBrace, "'}' to end precedencegroup")?;
        Ok(self.layout(
            SyntaxKind::PrecedenceGroupDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(precedencegroup_keyword),
                Some(name),
                Some(left_brace),
                Some(group_attributes),
                Some(right_brace),
            ],
        ))
    }

    fn parse_precedence_group_attribute_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        while !self.at([TokenKind::EndOfFile, TokenKind::RightBrace]) {
            let element = if self.at(Keyword::Associativity) {
                self.parse_precedence_group_value(
                    SyntaxKind::PrecedenceGroupAssociativity,
                    &[Keyword::Left, Keyword::Right, Keyword::None],
                    "'left', 'right' or 'none'",
                )?
            } else if self.at(Keyword::Assignment) {
                self.parse_precedence_group_value(
                    SyntaxKind::PrecedenceGroupAssignment,
                    &[Keyword::True, Keyword::False],
                    "'true' or 'false'",
                )?
            } else if self.at([Keyword::HigherThan, Keyword::LowerThan]) {
                self.parse_precedence_group_relation()?
            } else {
                break;
            };
            elements.push(element);
        }
        Ok(self.collection(SyntaxKind::PrecedenceGroupAttributeList, &elements))
    }

    fn parse_precedence_group_value(
        &mut self,
        kind: SyntaxKind,
        values: &[Keyword],
        what: &str,
    ) -> PResult<Raw<'a>> {
        let label = self.consume_keyword();
        let colon = self.expect(TokenKind::Colon, "':' in precedencegroup")?;
        let value = self.expect(values, what)?;
        Ok(self.layout(kind, &[Some(label), Some(colon), Some(value)]))
    }

    fn parse_precedence_group_relation(&mut self) -> PResult<Raw<'a>> {
        let label = self.consume_keyword();
        let colon = self.expect(TokenKind::Colon, "':' in precedencegroup")?;
        let mut names = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let name = self.expect_identifier(false, false)?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            names.push(self.layout(
                SyntaxKind::PrecedenceGroupName,
                &[Some(name), trailing_comma],
            ));
            if trailing_comma.is_none() || !self.has_progressed(&mut progress) {
                break;
            }
        }
        let names = self.collection(SyntaxKind::PrecedenceGroupNameList, &names);
        Ok(self.layout(
            SyntaxKind::PrecedenceGroupRelation,
            &[Some(label), Some(colon), Some(names)],
        ))
    }
}
