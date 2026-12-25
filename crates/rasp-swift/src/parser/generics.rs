use super::look::LoopProgress;
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const LAYOUT_SPECIFIERS: [Keyword; 9] = [
    Keyword::UTrivial,
    Keyword::UTrivialAtMost,
    Keyword::UUnknownLayout,
    Keyword::URefCountedObject,
    Keyword::UNativeRefCountedObject,
    Keyword::UClass,
    Keyword::UNativeClass,
    Keyword::UBridgeObject,
    Keyword::UTrivialStride,
];

const SAME_TYPE_OPERATORS: [TokenKind; 3] = [
    TokenKind::BinaryOperator,
    TokenKind::PrefixOperator,
    TokenKind::PostfixOperator,
];

impl<'a> Parser<'a> {
    pub(super) fn parse_optional_generic_parameters(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at_prefix("<") {
            return self.parse_generic_parameters().map(Some);
        }
        Ok(None)
    }

    pub(super) fn parse_generic_parameters(&mut self) -> PResult<Raw<'a>> {
        if !self.at(TokenKind::EndOfFile) {
            self.check_nesting()?;
        }
        let left_angle = self.expect_prefix("<", TokenKind::LeftAngle)?;
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let (parameter, has_trailing_comma) = self.parse_generic_parameter()?;
            elements.push(parameter);
            if !has_trailing_comma || self.at_prefix(">") || !self.has_progressed(&mut progress) {
                break;
            }
        }
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let right_angle = self.expect_prefix(">", TokenKind::RightAngle)?;
        let parameters = self.collection(SyntaxKind::GenericParameterList, &elements);
        Ok(self.layout(
            SyntaxKind::GenericParameterClause,
            &[
                Some(left_angle),
                Some(parameters),
                generic_where_clause,
                Some(right_angle),
            ],
        ))
    }

    fn parse_generic_parameter(&mut self) -> PResult<(Raw<'a>, bool)> {
        let attributes = self.parse_attribute_list()?;
        let specifier = self.consume_if([Keyword::Each, Keyword::Let]);
        let name = self.expect_identifier(true, false)?;
        let colon = self.consume_if(TokenKind::Colon);
        let inherited_type = match colon {
            None => None,
            Some(_) if self.at_generic_parameter_constraint() => Some(self.parse_type()?),
            Some(_) => return self.expected("type in generic parameter"),
        };
        let trailing_comma = self.consume_if(TokenKind::Comma);
        let parameter = self.layout(
            SyntaxKind::GenericParameter,
            &[
                Some(attributes),
                specifier,
                Some(name),
                colon,
                inherited_type,
                trailing_comma,
            ],
        );
        Ok((parameter, trailing_comma.is_some()))
    }

    fn at_generic_parameter_constraint(&self) -> bool {
        self.at((TokenKind::Identifier, Keyword::Protocol, Keyword::CapAny))
            || self.at_contextual_punctuator("~")
    }

    pub(super) fn parse_optional_generic_where_clause(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at(Keyword::Where) {
            return self.parse_generic_where_clause().map(Some);
        }
        Ok(None)
    }

    pub(super) fn parse_generic_where_clause(&mut self) -> PResult<Raw<'a>> {
        let where_keyword = self.expect(Keyword::Where, "'where'")?;
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let requirement = self.parse_generic_requirement()?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            if self.at_contextual_punctuator("&&") {
                return self
                    .error("expected ',' to separate the requirements of this 'where' clause");
            }
            elements.push(self.layout(
                SyntaxKind::GenericRequirement,
                &[Some(requirement), trailing_comma],
            ));
            if trailing_comma.is_none()
                || self.at(TokenKind::LeftBrace)
                || !self.has_progressed(&mut progress)
            {
                break;
            }
        }
        let requirements = self.collection(SyntaxKind::GenericRequirementList, &elements);
        Ok(self.layout(
            SyntaxKind::GenericWhereClause,
            &[Some(where_keyword), Some(requirements)],
        ))
    }

    fn parse_generic_requirement(&mut self) -> PResult<Raw<'a>> {
        let left_is_value = self.lookahead().can_parse_integer_literal();
        let left_type = self.parse_same_type_operand()?;
        if left_is_value {
            return self.parse_same_type_requirement(left_type);
        }
        if let Some(colon) = self.consume_if(TokenKind::Colon) {
            return self.parse_constraint_after_colon(left_type, colon);
        }
        if self.current.text() == "==" {
            return self.parse_same_type_requirement(left_type);
        }
        self.expected("':' or '==' to indicate a conformance or same-type requirement")
    }

    fn parse_same_type_operand(&mut self) -> PResult<Raw<'a>> {
        if self.lookahead().can_parse_integer_literal() {
            return Ok(self.parse_generic_value_literal());
        }
        self.parse_type()
    }

    fn parse_same_type_requirement(&mut self, left_type: Raw<'a>) -> PResult<Raw<'a>> {
        let equal = self.expect(SAME_TYPE_OPERATORS, "'==' in same type requirement")?;
        let right_type = self.parse_same_type_operand()?;
        Ok(self.layout(
            SyntaxKind::SameTypeRequirement,
            &[Some(left_type), Some(equal), Some(right_type)],
        ))
    }

    fn parse_constraint_after_colon(
        &mut self,
        left_type: Raw<'a>,
        colon: Raw<'a>,
    ) -> PResult<Raw<'a>> {
        let layout_specifier = self.find(LAYOUT_SPECIFIERS).and_then(|spec| spec.keyword);
        let Some(layout_specifier) = layout_specifier else {
            let right_type = self.parse_type()?;
            return Ok(self.layout(
                SyntaxKind::ConformanceRequirement,
                &[Some(left_type), Some(colon), Some(right_type)],
            ));
        };
        let specifier = self.eat(layout_specifier.into());
        let has_arguments = match layout_specifier {
            Keyword::UTrivial => self.at(TokenKind::LeftParen),
            Keyword::UTrivialAtMost | Keyword::UTrivialStride => true,
            _ => false,
        };
        let [left_paren, size, comma, alignment, right_paren] = if has_arguments {
            self.parse_layout_arguments()?
        } else {
            [None; 5]
        };
        Ok(self.layout(
            SyntaxKind::LayoutRequirement,
            &[
                Some(left_type),
                Some(colon),
                Some(specifier),
                left_paren,
                size,
                comma,
                alignment,
                right_paren,
            ],
        ))
    }

    fn parse_layout_arguments(&mut self) -> PResult<[Option<Raw<'a>>; 5]> {
        let left_paren = self.expect(TokenKind::LeftParen, "'(' in layout requirement")?;
        let size = self.expect(TokenKind::IntegerLiteral, "size in layout requirement")?;
        let comma = self.consume_if(TokenKind::Comma);
        let alignment = match comma {
            Some(_) => {
                Some(self.expect(TokenKind::IntegerLiteral, "alignment in layout requirement")?)
            }
            None => None,
        };
        let right_paren = self.expect(TokenKind::RightParen, "')' to end layout requirement")?;
        Ok([
            Some(left_paren),
            Some(size),
            comma,
            alignment,
            Some(right_paren),
        ])
    }
}
