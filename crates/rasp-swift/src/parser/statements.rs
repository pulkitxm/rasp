use super::expressions::{ExprFlavor, PatternContext};
use super::look::{Look, LoopProgress};
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const STATEMENT_STARTS: [Keyword; 15] = [
    Keyword::Break,
    Keyword::Continue,
    Keyword::Defer,
    Keyword::Do,
    Keyword::Fallthrough,
    Keyword::For,
    Keyword::Discard,
    Keyword::Guard,
    Keyword::If,
    Keyword::Repeat,
    Keyword::Return,
    Keyword::Switch,
    Keyword::Throw,
    Keyword::While,
    Keyword::Yield,
];

const SINGLE_VALUE_STATEMENTS: [Keyword; 2] = [Keyword::If, Keyword::Switch];

const SWITCH_CASE_STARTS: [Keyword; 2] = [Keyword::Case, Keyword::Default];

const NOT_RETURN_EXPR_STARTS: ([TokenKind; 7], [Keyword; 2]) = (
    [
        TokenKind::RightBrace,
        TokenKind::Semicolon,
        TokenKind::PoundIf,
        TokenKind::PoundEndif,
        TokenKind::PoundElse,
        TokenKind::PoundElseif,
        TokenKind::EndOfFile,
    ],
    SWITCH_CASE_STARTS,
);

impl<'a> Parser<'a> {
    pub(super) fn parse_statement(&mut self) -> PResult<Raw<'a>> {
        let label = self.consume_if_followed_by(TokenKind::Identifier, TokenKind::Colon);
        let statement = self.parse_unlabeled_statement()?;
        Ok(match label {
            Some((label, colon)) => self.layout(
                SyntaxKind::LabeledStmt,
                &[Some(label), Some(colon), Some(statement)],
            ),
            None => statement,
        })
    }

    fn parse_unlabeled_statement(&mut self) -> PResult<Raw<'a>> {
        let Some(keyword) = self.find(STATEMENT_STARTS).and_then(|spec| spec.keyword) else {
            return self.expected("statement");
        };
        match keyword {
            Keyword::For => self.parse_for_statement(),
            Keyword::While => self.parse_while_statement(),
            Keyword::Repeat => self.parse_repeat_statement(),
            Keyword::Do => self.parse_do_statement(),
            Keyword::Guard => self.parse_guard_statement(),
            Keyword::If => {
                let expression = self.parse_if_expression()?;
                Ok(self.layout(SyntaxKind::ExpressionStmt, &[Some(expression)]))
            }
            Keyword::Switch => {
                let expression = self.parse_switch_expression()?;
                Ok(self.layout(SyntaxKind::ExpressionStmt, &[Some(expression)]))
            }
            Keyword::Break => Ok(self.parse_control_transfer(SyntaxKind::BreakStmt)),
            Keyword::Continue => Ok(self.parse_control_transfer(SyntaxKind::ContinueStmt)),
            Keyword::Fallthrough => {
                let fallthrough_keyword = self.consume_keyword();
                Ok(self.layout(SyntaxKind::FallThroughStmt, &[Some(fallthrough_keyword)]))
            }
            Keyword::Discard => self.parse_keyword_and_expression(SyntaxKind::DiscardStmt),
            Keyword::Throw => self.parse_keyword_and_expression(SyntaxKind::ThrowStmt),
            Keyword::Yield => self.parse_keyword_and_expression(SyntaxKind::YieldStmt),
            Keyword::Return => self.parse_return_statement(),
            _ => self.parse_defer_statement(),
        }
    }

    pub(super) fn consume_keyword(&mut self) -> Raw<'a> {
        self.consume_any_token_as(TokenKind::Keyword)
    }

    fn parse_keyword_and_expression(&mut self, kind: SyntaxKind) -> PResult<Raw<'a>> {
        let keyword = self.consume_keyword();
        let expression = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
        Ok(self.layout(kind, &[Some(keyword), Some(expression)]))
    }

    fn parse_guard_statement(&mut self) -> PResult<Raw<'a>> {
        let guard_keyword = self.consume_keyword();
        let conditions = self.parse_condition_list()?;
        let else_keyword = self.expect(Keyword::Else, "'else' in 'guard' statement")?;
        let body = self.parse_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::GuardStmt,
            &[
                Some(guard_keyword),
                Some(conditions),
                Some(else_keyword),
                Some(body),
            ],
        ))
    }

    pub(super) fn parse_condition_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        let mut follows_optional_binding = false;
        loop {
            let condition = self.parse_condition_element(follows_optional_binding)?;
            follows_optional_binding = condition.kind == SyntaxKind::OptionalBindingCondition;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            if trailing_comma.is_none()
                && (self.at_contextual_punctuator("&&") || self.at(Keyword::Where))
            {
                return self.error("expected ',' joining parts of a multi-clause condition");
            }
            elements.push(self.layout(
                SyntaxKind::ConditionElement,
                &[Some(condition), trailing_comma],
            ));
            if trailing_comma.is_none() || !self.has_progressed(&mut progress) {
                break;
            }
        }
        Ok(self.collection(SyntaxKind::ConditionElementList, &elements))
    }

    fn parse_condition_element(&mut self, follows_optional_binding: bool) -> PResult<Raw<'a>> {
        if self.at([TokenKind::PoundAvailable, TokenKind::PoundUnavailable]) {
            return self.parse_pound_available_condition_element();
        }
        if let Some(case_keyword) = self.consume_if(Keyword::Case) {
            return self.parse_matching_pattern_condition(case_keyword);
        }
        if let Some(binding_specifier) = self.consume_if([Keyword::Let, Keyword::Var]) {
            return self.parse_optional_binding_condition(binding_specifier);
        }
        if self.at(Keyword::Inout) || (follows_optional_binding && self.peek_at(TokenKind::Equal)) {
            return self.expected("'let' in optional binding condition");
        }
        self.parse_expression(ExprFlavor::StmtCondition, PatternContext::None)
    }

    fn parse_matching_pattern_condition(&mut self, case_keyword: Raw<'a>) -> PResult<Raw<'a>> {
        let pattern = self.parse_matching_pattern(PatternContext::Matching)?;
        let type_annotation = self.parse_optional_type_annotation()?;
        let Some(initializer) = self.parse_optional_condition_initializer()? else {
            return self.expected("'=' and expression in pattern matching");
        };
        Ok(self.layout(
            SyntaxKind::MatchingPatternCondition,
            &[
                Some(case_keyword),
                Some(pattern),
                type_annotation,
                Some(initializer),
            ],
        ))
    }

    fn parse_optional_binding_condition(&mut self, binding_specifier: Raw<'a>) -> PResult<Raw<'a>> {
        let pattern = self.parse_matching_pattern(PatternContext::BindingIntroducer)?;
        let type_annotation = self.parse_optional_type_annotation()?;
        let initializer = self.parse_optional_condition_initializer()?;
        Ok(self.layout(
            SyntaxKind::OptionalBindingCondition,
            &[
                Some(binding_specifier),
                Some(pattern),
                type_annotation,
                initializer,
            ],
        ))
    }

    fn parse_optional_type_annotation(&mut self) -> PResult<Option<Raw<'a>>> {
        let Some(colon) = self.consume_if(TokenKind::Colon) else {
            return Ok(None);
        };
        let annotated_type = self.parse_type()?;
        Ok(Some(self.layout(
            SyntaxKind::TypeAnnotation,
            &[Some(colon), Some(annotated_type)],
        )))
    }

    fn parse_optional_condition_initializer(&mut self) -> PResult<Option<Raw<'a>>> {
        self.parse_optional_initializer_clause(ExprFlavor::StmtCondition)
    }

    pub(super) fn parse_optional_initializer_clause(
        &mut self,
        flavor: ExprFlavor,
    ) -> PResult<Option<Raw<'a>>> {
        let Some(equal) = self.consume_if(TokenKind::Equal) else {
            return Ok(None);
        };
        let value = self.parse_expression(flavor, PatternContext::None)?;
        Ok(Some(self.layout(
            SyntaxKind::InitializerClause,
            &[Some(equal), Some(value)],
        )))
    }

    fn parse_pound_available_condition_element(&mut self) -> PResult<Raw<'a>> {
        let keyword = self.consume_any_token();
        let left_paren = self.expect(TokenKind::LeftParen, "'(' in availability condition")?;
        let arguments = self.parse_availability_spec_list()?;
        let right_paren =
            self.expect(TokenKind::RightParen, "')' to end availability condition")?;
        if self.at_contextual_punctuator("==") && self.peek_at(Keyword::False) {
            return self.error("availability condition cannot be compared to 'false'");
        }
        Ok(self.layout(
            SyntaxKind::AvailabilityCondition,
            &[
                Some(keyword),
                Some(left_paren),
                Some(arguments),
                Some(right_paren),
            ],
        ))
    }

    fn parse_defer_statement(&mut self) -> PResult<Raw<'a>> {
        let defer_keyword = self.consume_keyword();
        let body = self.parse_code_block(true)?;
        Ok(self.layout(SyntaxKind::DeferStmt, &[Some(defer_keyword), Some(body)]))
    }

    fn parse_do_statement(&mut self) -> PResult<Raw<'a>> {
        let do_keyword = self.consume_keyword();
        let throws_clause = match self.consume_if(Keyword::Throws) {
            Some(throws_specifier) => Some(self.parse_throws_clause(throws_specifier)?),
            None => None,
        };
        let body = self.parse_code_block(true)?;
        let mut catch_clauses = Vec::new();
        while self.at(Keyword::Catch) {
            catch_clauses.push(self.parse_catch_clause()?);
        }
        let catch_clauses = self.collection(SyntaxKind::CatchClauseList, &catch_clauses);
        Ok(self.layout(
            SyntaxKind::DoStmt,
            &[
                Some(do_keyword),
                throws_clause,
                Some(body),
                Some(catch_clauses),
            ],
        ))
    }

    fn parse_catch_clause(&mut self) -> PResult<Raw<'a>> {
        let catch_keyword = self.consume_keyword();
        let mut catch_items = Vec::new();
        let mut progress = LoopProgress::default();
        let mut keep_going = !self.at(TokenKind::LeftBrace);
        while keep_going && self.has_progressed(&mut progress) {
            let pattern = if self.at((TokenKind::LeftBrace, Keyword::Where)) {
                None
            } else {
                Some(self.parse_matching_pattern(PatternContext::Matching)?)
            };
            let where_clause = self.parse_optional_where_clause()?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            catch_items.push(self.layout(
                SyntaxKind::CatchItem,
                &[pattern, where_clause, trailing_comma],
            ));
        }
        let body = self.parse_code_block(true)?;
        let catch_items = self.collection(SyntaxKind::CatchItemList, &catch_items);
        Ok(self.layout(
            SyntaxKind::CatchClause,
            &[Some(catch_keyword), Some(catch_items), Some(body)],
        ))
    }

    fn parse_optional_where_clause(&mut self) -> PResult<Option<Raw<'a>>> {
        let Some(where_keyword) = self.consume_if(Keyword::Where) else {
            return Ok(None);
        };
        let condition = self.parse_expression(ExprFlavor::StmtCondition, PatternContext::None)?;
        Ok(Some(self.layout(
            SyntaxKind::WhereClause,
            &[Some(where_keyword), Some(condition)],
        )))
    }

    fn parse_while_statement(&mut self) -> PResult<Raw<'a>> {
        let while_keyword = self.consume_keyword();
        if self.at(TokenKind::LeftBrace) {
            return self.expected("expression in 'while' statement");
        }
        let conditions = self.parse_condition_list()?;
        let body = self.parse_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::WhileStmt,
            &[Some(while_keyword), Some(conditions), Some(body)],
        ))
    }

    fn parse_repeat_statement(&mut self) -> PResult<Raw<'a>> {
        let repeat_keyword = self.consume_keyword();
        let body = self.parse_code_block(true)?;
        let while_keyword = self.expect(Keyword::While, "'while' in 'repeat' statement")?;
        let condition = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
        Ok(self.layout(
            SyntaxKind::RepeatStmt,
            &[
                Some(repeat_keyword),
                Some(body),
                Some(while_keyword),
                Some(condition),
            ],
        ))
    }

    fn parse_for_statement(&mut self) -> PResult<Raw<'a>> {
        let for_keyword = self.consume_keyword();
        let try_keyword = self.consume_if(Keyword::Try);
        let await_keyword = self.consume_if(Keyword::Await);
        let unsafe_keyword = if self.peek_at((Keyword::In, TokenKind::Colon)) {
            None
        } else {
            self.consume_if(Keyword::Unsafe)
        };
        let case_keyword = self.consume_if(Keyword::Case);
        let (pattern, type_annotation) = if case_keyword.is_some() {
            let pattern = self.parse_matching_pattern(PatternContext::Matching)?;
            (pattern, self.parse_optional_type_annotation()?)
        } else {
            self.parse_typed_pattern(false)?
        };
        let in_keyword = self.expect(Keyword::In, "'in' in 'for' statement")?;
        if self.at(TokenKind::LeftBrace) {
            return self.expected("Sequence expression for for-each loop");
        }
        let sequence = self.parse_expression(ExprFlavor::StmtCondition, PatternContext::None)?;
        let where_clause = self.parse_optional_where_clause()?;
        let body = self.parse_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::ForStmt,
            &[
                Some(for_keyword),
                try_keyword,
                await_keyword,
                unsafe_keyword,
                case_keyword,
                Some(pattern),
                type_annotation,
                Some(in_keyword),
                Some(sequence),
                where_clause,
                Some(body),
            ],
        ))
    }

    fn is_start_of_return_expr(&self) -> bool {
        if self.at(NOT_RETURN_EXPR_STARTS) {
            return false;
        }
        if self.at(SINGLE_VALUE_STATEMENTS) {
            return true;
        }
        if self.at_start_of_statement(true) || self.at_start_of_declaration(true, false) {
            return false;
        }
        !(self.at_start_of_line() && self.at_start_of_switch_case())
    }

    fn parse_return_statement(&mut self) -> PResult<Raw<'a>> {
        let return_keyword = self.consume_keyword();
        let expression = if self.is_start_of_return_expr() {
            Some(self.parse_expression(ExprFlavor::Basic, PatternContext::None)?)
        } else {
            None
        };
        Ok(self.layout(SyntaxKind::ReturnStmt, &[Some(return_keyword), expression]))
    }

    fn parse_control_transfer(&mut self, kind: SyntaxKind) -> Raw<'a> {
        let keyword = self.consume_keyword();
        let target = self
            .at_control_transfer_target()
            .then(|| self.consume_any_token());
        self.layout(kind, &[Some(keyword), target])
    }

    fn at_control_transfer_target(&self) -> bool {
        !self.at_start_of_line()
            && self.at(TokenKind::Identifier)
            && !self.at_start_of_statement(true)
            && !self.at_start_of_declaration(true, false)
    }
}

impl Look<'_> {
    pub(super) fn at_contextual_keyword_prefixed_syntax(
        &self,
        expr_flavor: ExprFlavor,
        accept_closure: bool,
        prefer_postfix_expr: bool,
        allow_next_line_operand: bool,
    ) -> bool {
        let next = self.peek();
        if next.is_at_start_of_line && !allow_next_line_operand {
            return false;
        }
        match next.kind {
            TokenKind::Identifier
            | TokenKind::DollarIdentifier
            | TokenKind::Wildcard
            | TokenKind::IntegerLiteral
            | TokenKind::FloatLiteral
            | TokenKind::StringQuote
            | TokenKind::MultilineStringQuote
            | TokenKind::SingleQuote
            | TokenKind::RawStringPoundDelimiter
            | TokenKind::RegexSlash
            | TokenKind::RegexPoundDelimiter
            | TokenKind::PrefixAmpersand
            | TokenKind::PrefixOperator
            | TokenKind::AtSign
            | TokenKind::Backslash
            | TokenKind::Pound => true,
            TokenKind::Keyword => matches!(
                next.keyword,
                Some(
                    Keyword::CapAny
                        | Keyword::CapSelf
                        | Keyword::SelfKw
                        | Keyword::Super
                        | Keyword::Init
                        | Keyword::True
                        | Keyword::False
                        | Keyword::Nil
                        | Keyword::Repeat
                        | Keyword::Try
                        | Keyword::If
                        | Keyword::Switch
                )
            ),
            TokenKind::Period | TokenKind::LeftParen | TokenKind::LeftSquare => {
                !prefer_postfix_expr && next.leading_len + self.current.trailing_len != 0
            }
            TokenKind::LeftBrace => {
                let mut lookahead = self.lookahead();
                lookahead.skip_token();
                accept_closure && lookahead.at_valid_trailing_closure(expr_flavor)
            }
            _ => false,
        }
    }

    pub(super) fn at_start_of_statement(&self, prefer_expr: bool) -> bool {
        let mut lookahead = self.lookahead();
        loop {
            lookahead.skip_if_followed_by(TokenKind::Identifier, TokenKind::Colon);
            match lookahead
                .find(STATEMENT_STARTS)
                .and_then(|spec| spec.keyword)
            {
                Some(Keyword::Repeat) => return lookahead.peek_at(TokenKind::LeftBrace),
                Some(Keyword::Yield | Keyword::Discard) => {
                    return lookahead.at_contextual_keyword_prefixed_syntax(
                        ExprFlavor::Basic,
                        false,
                        true,
                        false,
                    );
                }
                Some(_) => return true,
                None => {
                    if prefer_expr
                        || !lookahead.skip_if(Keyword::Try)
                        || lookahead.at(SINGLE_VALUE_STATEMENTS)
                    {
                        return false;
                    }
                }
            }
        }
    }

    pub(super) fn at_start_of_switch_case(&self) -> bool {
        let mut lookahead = self.lookahead();
        let has_attribute = lookahead.consume_attribute_list();
        (has_attribute && lookahead.at(TokenKind::RightBrace)) || lookahead.at(SWITCH_CASE_STARTS)
    }

    pub(super) fn at_start_of_conditional_switch_cases(&self) -> bool {
        if !self.at(TokenKind::PoundIf) {
            return self.at_start_of_switch_case();
        }
        let mut lookahead = self.lookahead();
        let mut progress = LoopProgress::default();
        loop {
            lookahead.skip_token();
            lookahead.skip_until_end_of_line();
            if !(lookahead.at([
                TokenKind::PoundIf,
                TokenKind::PoundElseif,
                TokenKind::PoundElse,
            ]) && lookahead.has_progressed(&mut progress))
            {
                return lookahead.at_start_of_switch_case();
            }
        }
    }
}
