use super::declarations::DeclAttributes;
use super::look::LoopProgress;
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

impl<'a> Parser<'a> {
    pub(super) fn parse_nominal_type_declaration(
        &mut self,
        kind: SyntaxKind,
        attrs: DeclAttributes<'a>,
    ) -> PResult<Raw<'a>> {
        let introducer_keyword = self.consume_any_token_as(TokenKind::Keyword);
        let name = self.expect_identifier(false, false)?;
        let primary_or_generics = if !self.at_prefix("<") {
            None
        } else if kind == SyntaxKind::ProtocolDecl {
            Some(self.parse_primary_associated_types()?)
        } else {
            Some(self.parse_generic_parameters()?)
        };
        let inheritance_clause = self.parse_optional_inheritance()?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let member_block = self.parse_member_block()?;
        Ok(self.layout(
            kind,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(introducer_keyword),
                Some(name),
                primary_or_generics,
                inheritance_clause,
                generic_where_clause,
                Some(member_block),
            ],
        ))
    }

    pub(super) fn parse_optional_inheritance(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at(TokenKind::Colon) {
            return self.parse_inheritance().map(Some);
        }
        Ok(None)
    }

    fn parse_inheritance(&mut self) -> PResult<Raw<'a>> {
        let colon = self.expect(TokenKind::Colon, "':' to begin inheritance clause")?;
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let inherited = match self.consume_if(Keyword::Class) {
                Some(class_keyword) => {
                    self.layout(SyntaxKind::ClassRestrictionType, &[Some(class_keyword)])
                }
                None => self.parse_type()?,
            };
            let trailing_comma = self.consume_if(TokenKind::Comma);
            elements.push(self.layout(
                SyntaxKind::InheritedType,
                &[Some(inherited), trailing_comma],
            ));
            if trailing_comma.is_none() || !self.has_progressed(&mut progress) {
                break;
            }
        }
        let inherited_types = self.collection(SyntaxKind::InheritedTypeList, &elements);
        Ok(self.layout(
            SyntaxKind::InheritanceClause,
            &[Some(colon), Some(inherited_types)],
        ))
    }

    fn parse_primary_associated_types(&mut self) -> PResult<Raw<'a>> {
        let left_angle = self.consume_prefix("<", TokenKind::LeftAngle);
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let name = self.expect_identifier(true, false)?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            elements.push(self.layout(
                SyntaxKind::PrimaryAssociatedType,
                &[Some(name), trailing_comma],
            ));
            if self.at_prefix(">")
                || trailing_comma.is_none()
                || !self.has_progressed(&mut progress)
            {
                break;
            }
        }
        let right_angle = self.expect_prefix(">", TokenKind::RightAngle)?;
        let types = self.collection(SyntaxKind::PrimaryAssociatedTypeList, &elements);
        Ok(self.layout(
            SyntaxKind::PrimaryAssociatedTypeClause,
            &[Some(left_angle), Some(types), Some(right_angle)],
        ))
    }
}
