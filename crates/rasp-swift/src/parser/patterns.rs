use super::expressions::{ExprFlavor, PatternContext};
use super::look::Look;
use super::{PResult, Parser, TokenSpec};
use crate::lexer::Lexeme;
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const BINDING_SPECIFIERS: [Keyword; 5] = [
    Keyword::Let,
    Keyword::Var,
    Keyword::Inout,
    Keyword::UBorrowing,
    Keyword::Borrowing,
];

const CONTEXTUAL_PARAMETER_KEYWORDS: [Keyword; 11] = [
    Keyword::Isolated,
    Keyword::Some,
    Keyword::Any,
    Keyword::Each,
    Keyword::Repeat,
    Keyword::UuShared,
    Keyword::UuOwned,
    Keyword::UConst,
    Keyword::Borrowing,
    Keyword::Consuming,
    Keyword::Sending,
];

impl<'a> Parser<'a> {
    pub(super) fn parse_pattern(&mut self) -> PResult<Raw<'a>> {
        if let Some(left_paren) = self.consume_if(TokenKind::LeftParen) {
            return self.parse_tuple_pattern(left_paren);
        }
        if let Some(wildcard) = self.consume_if(TokenKind::Wildcard) {
            return Ok(self.layout(SyntaxKind::WildcardPattern, &[Some(wildcard)]));
        }
        if let Some(identifier) = self.consume_if(TokenKind::Identifier) {
            return Ok(self.layout(SyntaxKind::IdentifierPattern, &[Some(identifier)]));
        }
        let binding_specifier = self.expect(BINDING_SPECIFIERS, "pattern")?;
        let pattern = self.parse_pattern()?;
        Ok(self.layout(
            SyntaxKind::ValueBindingPattern,
            &[Some(binding_specifier), Some(pattern)],
        ))
    }

    fn parse_tuple_pattern(&mut self, left_paren: Raw<'a>) -> PResult<Raw<'a>> {
        let elements = self.parse_pattern_tuple_elements()?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end tuple pattern")?;
        Ok(self.layout(
            SyntaxKind::TuplePattern,
            &[Some(left_paren), Some(elements), Some(right_paren)],
        ))
    }

    pub(super) fn parse_typed_pattern(
        &mut self,
        allow_recovery_from_missing_colon: bool,
    ) -> PResult<(Raw<'a>, Option<Raw<'a>>)> {
        let pattern = self.parse_pattern()?;
        if let Some(colon) = self.consume_if(TokenKind::Colon) {
            let result_type = self.parse_result_type()?;
            let annotation = self.layout(
                SyntaxKind::TypeAnnotation,
                &[Some(colon), Some(result_type)],
            );
            return Ok((pattern, Some(annotation)));
        }
        if allow_recovery_from_missing_colon
            && !self.at_start_of_line()
            && self.lookahead().can_parse_type()
        {
            return self.expected("':' in type annotation");
        }
        Ok((pattern, None))
    }

    pub(super) fn parse_pattern_tuple_elements(&mut self) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let mut elements = Vec::new();
        let mut keep_going = true;
        while keep_going && !self.at([TokenKind::EndOfFile, TokenKind::RightParen]) {
            let (label, colon) = self
                .consume_if_followed_by(TokenKind::Identifier, TokenKind::Colon)
                .unzip();
            let pattern = self.parse_pattern()?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            elements.push(self.layout(
                SyntaxKind::TuplePatternElement,
                &[label, colon, Some(pattern), trailing_comma],
            ));
        }
        Ok(self.collection(SyntaxKind::TuplePatternElementList, &elements))
    }

    pub(super) fn parse_matching_pattern(&mut self, context: PatternContext) -> PResult<Raw<'a>> {
        self.deeper(|parser| parser.parse_matching_pattern_inside(context))
    }

    fn parse_matching_pattern_inside(&mut self, context: PatternContext) -> PResult<Raw<'a>> {
        if let Some(is_keyword) = self.consume_if(Keyword::Is) {
            let checked_type = self.parse_type()?;
            return Ok(self.layout(
                SyntaxKind::IsTypePattern,
                &[Some(is_keyword), Some(checked_type)],
            ));
        }
        if let Some(introducer) = self.find_pattern_binding() {
            let binding_specifier = self.eat(introducer);
            let pattern = self.parse_matching_pattern(PatternContext::BindingIntroducer)?;
            return Ok(self.layout(
                SyntaxKind::ValueBindingPattern,
                &[Some(binding_specifier), Some(pattern)],
            ));
        }
        let expression = self.parse_sequence_expression(ExprFlavor::StmtCondition, context)?;
        if expression.kind == SyntaxKind::PatternExpr {
            return Ok(expression.children()[0].expect("a pattern expression has a pattern"));
        }
        Ok(self.layout(SyntaxKind::ExpressionPattern, &[Some(expression)]))
    }
}

impl<'a> Look<'a> {
    pub(super) fn find_pattern_binding(&self) -> Option<TokenSpec> {
        self.find(BINDING_SPECIFIERS)
            .filter(|introducer| self.should_parse_pattern_binding(*introducer))
    }

    fn should_parse_pattern_binding(&self, introducer: TokenSpec) -> bool {
        match introducer.keyword {
            Some(Keyword::UBorrowing | Keyword::Borrowing) => self.peek_at([
                TokenSpec::from(TokenKind::Identifier).on_same_line(),
                TokenSpec::from(TokenKind::Wildcard).on_same_line(),
            ]),
            _ => true,
        }
    }

    pub(super) fn starts_parameter_name(
        &self,
        is_closure: bool,
        allow_misplaced_specifier_recovery: bool,
    ) -> bool {
        let mut lookahead = self.lookahead();
        if allow_misplaced_specifier_recovery {
            while lookahead.can_have_parameter_specifier()
                && lookahead.skip_if(super::parameters::SIMPLE_TYPE_SPECIFIERS)
            {}
        }
        lookahead.consume_start_of_parameter_name(is_closure)
    }

    pub(super) fn consume_start_of_parameter_name(&mut self, is_closure: bool) -> bool {
        if !self.at_argument_label(true) {
            return false;
        }
        let next = *self.peek();
        if next.kind == TokenKind::Colon {
            return true;
        }
        if next.is_argument_label(true) {
            if !self.at(CONTEXTUAL_PARAMETER_KEYWORDS) {
                return true;
            }
            self.skip_token();
            return self.at_argument_label(true) && self.peek().kind == TokenKind::Colon;
        }
        !is_type_postfix(&next) && is_closure
    }
}

const fn is_type_postfix(lexeme: &Lexeme<'_>) -> bool {
    matches!(
        lexeme.kind,
        TokenKind::PostfixQuestionMark | TokenKind::ExclamationMark
    )
}
