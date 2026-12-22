use super::expressions::ExprFlavor;
use super::look::{Look, LoopProgress};
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const SHORTHAND_PARAMETER_TOKENS: [TokenKind; 2] = [TokenKind::Identifier, TokenKind::Wildcard];

impl<'a> Parser<'a> {
    pub(super) fn parse_closure_expression(&mut self) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let left_brace = self.expect(TokenKind::LeftBrace, "'{' to start closure")?;
        let signature = self.parse_closure_signature_if_present()?;
        let statements =
            self.parse_code_block_item_list(true, |parser| parser.at_end_of_code_block())?;
        let right_brace = self.expect(TokenKind::RightBrace, "'}' to end closure")?;
        Ok(self.layout(
            SyntaxKind::ClosureExpr,
            &[
                Some(left_brace),
                signature,
                Some(statements),
                Some(right_brace),
            ],
        ))
    }

    fn parse_closure_signature_if_present(&mut self) -> PResult<Option<Raw<'a>>> {
        if !self.at([
            TokenKind::AtSign,
            TokenKind::LeftParen,
            TokenKind::LeftSquare,
            TokenKind::Wildcard,
            TokenKind::Identifier,
        ]) || !self.can_parse_closure_signature()
        {
            return Ok(None);
        }
        let attributes = self.parse_attribute_list()?;
        let capture = if self.at(TokenKind::LeftSquare) {
            Some(self.parse_closure_capture_clause()?)
        } else {
            None
        };
        let mut parameter_clause = None;
        let mut effect_specifiers = None;
        let mut return_clause = None;
        if !self.at(Keyword::In) {
            parameter_clause = Some(self.parse_closure_parameters()?);
            effect_specifiers = self.parse_type_effect_specifiers()?;
            if self.at(TokenKind::Arrow) {
                return_clause = Some(self.parse_function_return_clause(false)?);
            }
        }
        let in_keyword = self.expect(Keyword::In, "'in' in closure signature")?;
        Ok(Some(self.layout(
            SyntaxKind::ClosureSignature,
            &[
                Some(attributes),
                capture,
                parameter_clause,
                effect_specifiers,
                return_clause,
                Some(in_keyword),
            ],
        )))
    }

    fn parse_closure_capture_clause(&mut self) -> PResult<Raw<'a>> {
        let left_square = self.consume_any_token();
        let mut elements = Vec::new();
        let mut keep_going = true;
        while keep_going && !self.at(TokenKind::RightSquare) {
            let specifier = self.parse_closure_capture_specifiers()?;
            let name = self.expect(
                (TokenKind::Identifier, Keyword::SelfKw),
                "name in capture list",
            )?;
            let initializer = if self.at(TokenKind::Equal) {
                Some(self.parse_initializer_clause()?)
            } else {
                None
            };
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            elements.push(self.layout(
                SyntaxKind::ClosureCapture,
                &[specifier, Some(name), initializer, trailing_comma],
            ));
        }
        let right_square = self.expect(TokenKind::RightSquare, "']' to end capture list")?;
        let items = self.collection(SyntaxKind::ClosureCaptureList, &elements);
        Ok(self.layout(
            SyntaxKind::ClosureCaptureClause,
            &[Some(left_square), Some(items), Some(right_square)],
        ))
    }

    fn parse_closure_capture_specifiers(&mut self) -> PResult<Option<Raw<'a>>> {
        let mut children = [None; 4];
        if let Some(weak) = self.consume_if(Keyword::Weak) {
            children[0] = Some(weak);
        } else if let Some(unowned) = self.consume_if(Keyword::Unowned) {
            children[0] = Some(unowned);
            if let Some(left_paren) = self.consume_if(TokenKind::LeftParen) {
                let detail = self.expect([Keyword::Safe, Keyword::Unsafe], "'safe' or 'unsafe'")?;
                let right_paren = self.expect(TokenKind::RightParen, "')'")?;
                children[1..].copy_from_slice(&[left_paren, detail, right_paren].map(Some));
            }
        } else {
            return Ok(None);
        }
        Ok(Some(
            self.layout(SyntaxKind::ClosureCaptureSpecifier, &children),
        ))
    }

    fn parse_closure_parameters(&mut self) -> PResult<Raw<'a>> {
        if self.at(TokenKind::LeftParen) || self.peek_at(TokenKind::Colon) {
            return self.parse_parameter_clause(
                SyntaxKind::ClosureParameterClause,
                SyntaxKind::ClosureParameterList,
                Self::parse_closure_parameter,
            );
        }
        let mut parameters = Vec::new();
        let mut keep_going = true;
        while keep_going {
            let name = self.expect(SHORTHAND_PARAMETER_TOKENS, "closure parameter")?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            parameters.push(self.layout(
                SyntaxKind::ClosureShorthandParameter,
                &[Some(name), trailing_comma],
            ));
        }
        Ok(self.collection(SyntaxKind::ClosureShorthandParameterList, &parameters))
    }

    pub(super) fn parse_trailing_closures_if_present(
        &mut self,
        flavor: ExprFlavor,
    ) -> PResult<(Option<Raw<'a>>, Raw<'a>)> {
        if flavor == ExprFlavor::Basic
            && self.at(TokenKind::LeftBrace)
            && self.at_valid_trailing_closure(flavor)
        {
            let (closure, additional_closures) = self.parse_trailing_closures()?;
            return Ok((Some(closure), additional_closures));
        }
        let none = self.collection(SyntaxKind::MultipleTrailingClosureElementList, &[]);
        Ok((None, none))
    }

    pub(super) fn parse_trailing_closures(&mut self) -> PResult<(Raw<'a>, Raw<'a>)> {
        let first_closure = self.parse_closure_expression()?;
        let mut elements = Vec::new();
        while self.at_start_of_labelled_trailing_closure() {
            let label = self.parse_argument_label()?;
            let colon = self.expect(TokenKind::Colon, "':' in trailing closure")?;
            let closure = self.parse_closure_expression()?;
            elements.push(self.layout(
                SyntaxKind::MultipleTrailingClosureElement,
                &[Some(label), Some(colon), Some(closure)],
            ));
        }
        let elements = self.collection(SyntaxKind::MultipleTrailingClosureElementList, &elements);
        Ok((first_closure, elements))
    }
}

impl<'a> Look<'a> {
    fn at_start_of_labelled_trailing_closure(&self) -> bool {
        if !self.at_argument_label(false)
            || self.at(Keyword::Default)
            || !self.peek_at(TokenKind::Colon)
        {
            return false;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        lookahead.peek_at(TokenKind::LeftBrace) || lookahead.peek().is_editor_placeholder()
    }

    pub(super) fn at_valid_trailing_closure(&self, flavor: ExprFlavor) -> bool {
        if self.at_start_of_get_set_accessor() || self.peek_at(Keyword::Case) {
            return false;
        }
        if flavor != ExprFlavor::StmtCondition {
            return true;
        }
        if self.peek().is_at_start_of_line {
            return false;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        let mut progress = LoopProgress::default();
        while !lookahead.at([
            TokenKind::EndOfFile,
            TokenKind::RightBrace,
            TokenKind::PoundEndif,
            TokenKind::PoundElse,
            TokenKind::PoundElseif,
        ]) && lookahead.has_progressed(&mut progress)
        {
            lookahead.skip_single();
        }
        lookahead.skip_if(TokenKind::RightBrace) && lookahead.at_continuation_of_condition()
    }

    fn at_continuation_of_condition(&self) -> bool {
        if self.at((TokenKind::LeftBrace, Keyword::Where, TokenKind::Comma)) {
            return true;
        }
        let continues_expression = self.at((
            [
                TokenKind::LeftSquare,
                TokenKind::LeftParen,
                TokenKind::Period,
                TokenKind::PostfixQuestionMark,
                TokenKind::InfixQuestionMark,
                TokenKind::ExclamationMark,
                TokenKind::Colon,
                TokenKind::Equal,
                TokenKind::PostfixOperator,
                TokenKind::BinaryOperator,
            ],
            [Keyword::Is, Keyword::As],
        ));
        continues_expression && !self.at_start_of_line()
    }

    pub(super) fn at_effect_specifier(&self) -> bool {
        self.at((
            [Keyword::Async, Keyword::Reasync],
            TokenSpec::from(Keyword::Await).on_same_line(),
        )) || self.at_throws_specifier()
    }

    fn at_throws_specifier(&self) -> bool {
        self.at((
            [Keyword::Rethrows, Keyword::Throws],
            [Keyword::Throw, Keyword::Try].map(|keyword| TokenSpec::from(keyword).on_same_line()),
        ))
    }

    pub(super) fn consume_effects_specifiers(&mut self) {
        while self.at_effect_specifier() {
            let is_throws_specifier = self.at_throws_specifier();
            self.skip_token();
            if is_throws_specifier && self.skip_if(TokenKind::LeftParen) {
                self.can_parse_simple_or_composition_type();
                self.skip_if(TokenKind::RightParen);
            }
        }
    }

    fn can_parse_closure_signature(&self) -> bool {
        let mut lookahead = self.lookahead();
        while lookahead.skip_if(TokenKind::AtSign) {
            if !lookahead.at(TokenKind::Identifier) {
                break;
            }
            lookahead.can_parse_custom_attribute();
        }
        if lookahead.skip_if(TokenKind::LeftSquare) {
            lookahead.skip_until(TokenKind::RightSquare, TokenKind::RightSquare);
            if !lookahead.skip_if(TokenKind::RightSquare) {
                return false;
            }
        }
        if !lookahead.skip_closure_parameters() {
            return false;
        }
        lookahead.skip_if(TokenKind::RightParen);
        lookahead.consume_effects_specifiers();
        let saw_top_level_arrow = lookahead.skip_if(TokenKind::Arrow);
        if saw_top_level_arrow {
            if !lookahead.can_parse_type() {
                return false;
            }
            lookahead.consume_effects_specifiers();
        }
        lookahead.at(Keyword::In) || saw_top_level_arrow
    }

    fn skip_closure_parameters(&mut self) -> bool {
        if self.at(TokenKind::LeftParen) {
            let mut progress = LoopProgress::default();
            while !self.at((
                [
                    TokenKind::EndOfFile,
                    TokenKind::RightBrace,
                    TokenKind::Arrow,
                ],
                Keyword::In,
            )) && self.has_progressed(&mut progress)
            {
                self.skip_single();
            }
            return true;
        }
        if !self.skip_if(SHORTHAND_PARAMETER_TOKENS) {
            return true;
        }
        while (!self.skip_if(TokenKind::Colon) || self.can_parse_type())
            && self.skip_if(TokenKind::Comma)
        {
            if !self.skip_if(SHORTHAND_PARAMETER_TOKENS) {
                return false;
            }
        }
        true
    }
}
