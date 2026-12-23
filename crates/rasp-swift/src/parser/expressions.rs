use super::look::Look;
use super::names::DeclNameOptions;
use super::{PResult, Parser, TokenSpec, is_contextual_punctuator};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const EXPRESSION_MODIFIERS: [Keyword; 9] = [
    Keyword::Await,
    Keyword::Try,
    Keyword::Borrow,
    Keyword::Consume,
    Keyword::Copy,
    Keyword::Repeat,
    Keyword::Each,
    Keyword::Any,
    Keyword::Unsafe,
];

const SINGLE_VALUE_STATEMENTS: [Keyword; 2] = [Keyword::If, Keyword::Switch];

const PREFIX_OPERATORS: [TokenKind; 3] = [
    TokenKind::Backslash,
    TokenKind::PrefixAmpersand,
    TokenKind::PrefixOperator,
];

const PRIMARY_EXPRESSION_TOKENS: [TokenKind; 19] = [
    TokenKind::ColonColon,
    TokenKind::DollarIdentifier,
    TokenKind::FloatLiteral,
    TokenKind::Identifier,
    TokenKind::IntegerLiteral,
    TokenKind::LeftBrace,
    TokenKind::LeftParen,
    TokenKind::LeftSquare,
    TokenKind::Period,
    TokenKind::Pound,
    TokenKind::PoundAvailable,
    TokenKind::PoundUnavailable,
    TokenKind::RegexSlash,
    TokenKind::RegexPoundDelimiter,
    TokenKind::Wildcard,
    TokenKind::RawStringPoundDelimiter,
    TokenKind::StringQuote,
    TokenKind::MultilineStringQuote,
    TokenKind::SingleQuote,
];

const PRIMARY_EXPRESSION_KEYWORDS: [Keyword; 10] = [
    Keyword::CapAny,
    Keyword::CapSelf,
    Keyword::Deinit,
    Keyword::False,
    Keyword::Init,
    Keyword::Nil,
    Keyword::SelfKw,
    Keyword::Subscript,
    Keyword::Super,
    Keyword::True,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExprFlavor {
    Basic,
    StmtCondition,
    PoundIfDirective,
    AttributeArguments,
}

impl ExprFlavor {
    const fn call_argument_flavor(self) -> Self {
        match self {
            Self::AttributeArguments => self,
            Self::Basic | Self::StmtCondition | Self::PoundIfDirective => Self::Basic,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternContext {
    None,
    Matching,
    BindingIntroducer,
}

type OperatorAndOperand<'a> = (Raw<'a>, Option<Raw<'a>>);

impl<'a> Look<'a> {
    pub(super) fn at_start_of_expression(&self) -> bool {
        if self.is_at_module_selector() {
            let mut lookahead = self.lookahead();
            lookahead.consume_module_selector_tokens_if_present();
            return lookahead.at_start_of_expression();
        }
        if self.at(EXPRESSION_MODIFIERS) {
            let mut lookahead = self.lookahead();
            lookahead.skip_token();
            if lookahead.at(SINGLE_VALUE_STATEMENTS)
                || !(lookahead.at_start_of_declaration(true, false)
                    || lookahead.at_start_of_statement(false))
            {
                return true;
            }
            return lookahead.at_start_of_line();
        }
        self.at((
            PREFIX_OPERATORS,
            PRIMARY_EXPRESSION_TOKENS,
            PRIMARY_EXPRESSION_KEYWORDS,
            SINGLE_VALUE_STATEMENTS,
        )) || self.at(TokenKind::AtSign) && self.peek_at(TokenKind::StringQuote)
    }

    fn can_parse_nonisolated_as_specifier_in_expression_context(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.skip_if(Keyword::Nonisolated)
            && lookahead.skip_if(TokenSpec::from(TokenKind::LeftParen).on_same_line())
            && lookahead.skip_if(TokenSpec::from(Keyword::Nonsending).on_same_line())
            && lookahead.at(TokenSpec::from(TokenKind::RightParen).on_same_line())
    }

    fn at_start_of_postfix_if_config(&self) -> bool {
        let mut lookahead = self.lookahead();
        while lookahead.skip_if(TokenKind::PoundIf) {
            lookahead.skip_until_end_of_line();
        }
        lookahead.at(TokenKind::Period)
            && (lookahead.peek().is_lexer_classified_keyword()
                || lookahead.peek_at(TokenKind::Identifier))
    }

    fn is_in_binding_pattern_position(&self) -> bool {
        if is_contextual_punctuator(self.peek(), "<") {
            let mut lookahead = self.lookahead();
            lookahead.skip_token();
            return !lookahead.can_parse_as_generic_argument_list();
        }
        !self.peek_at([
            TokenKind::Period,
            TokenKind::LeftParen,
            TokenKind::LeftSquare,
        ])
    }
}

impl<'a> Parser<'a> {
    pub(super) fn parse_expression(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        if pattern != PatternContext::None
            && (self.at(Keyword::Is) || self.find_pattern_binding().is_some())
        {
            let pattern = self.parse_matching_pattern(PatternContext::Matching)?;
            return Ok(self.layout(SyntaxKind::PatternExpr, &[Some(pattern)]));
        }
        self.parse_sequence_expression(flavor, pattern)
    }

    pub(super) fn parse_sequence_expression(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let mut elements = vec![self.parse_sequence_operand(flavor, pattern)?];
        while !(flavor == ExprFlavor::PoundIfDirective && self.at_start_of_line())
            && let Some((operator, operand)) =
                self.parse_sequence_expression_operator(flavor, pattern)?
        {
            elements.push(operator);
            elements.push(match operand {
                Some(operand) => operand,
                None => self.parse_sequence_operand(flavor, pattern)?,
            });
        }
        if let [element] = elements[..] {
            return Ok(element);
        }
        let elements = self.collection(SyntaxKind::ExprList, &elements);
        Ok(self.layout(SyntaxKind::SequenceExpr, &[Some(elements)]))
    }

    fn parse_sequence_operand(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        if flavor == ExprFlavor::PoundIfDirective && self.at_start_of_line() {
            return self.expected("expression in conditional compilation directive");
        }
        self.parse_sequence_expression_element(flavor, pattern)
    }

    fn parse_sequence_expression_operator(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Option<OperatorAndOperand<'a>>> {
        match self.current.kind {
            TokenKind::BinaryOperator => {
                let operator = self.consume_any_token();
                let operator = self.layout(SyntaxKind::BinaryOperatorExpr, &[Some(operator)]);
                return Ok(Some((operator, None)));
            }
            TokenKind::InfixQuestionMark => {
                let operator = self.parse_unresolved_ternary_expr(flavor, pattern)?;
                return Ok(Some((operator, None)));
            }
            TokenKind::Equal if pattern == PatternContext::None => {
                let equal = self.consume_any_token();
                let operator = self.layout(SyntaxKind::AssignmentExpr, &[Some(equal)]);
                return Ok(Some((operator, None)));
            }
            _ => {}
        }
        if let Some(is_keyword) = self.find(Keyword::Is) {
            let (operator, operand) = self.parse_unresolved_is_expr(is_keyword)?;
            return Ok(Some((operator, Some(operand))));
        }
        if let Some(as_keyword) = self.find(Keyword::As) {
            let (operator, operand) = self.parse_unresolved_as_expr(as_keyword)?;
            return Ok(Some((operator, Some(operand))));
        }
        if self.at((TokenKind::Arrow, Keyword::Throws))
            || self.at(Keyword::Async) && self.peek_at((TokenKind::Arrow, Keyword::Throws))
        {
            return Ok(Some((self.parse_arrow_expr()?, None)));
        }
        Ok(None)
    }

    fn parse_unresolved_ternary_expr(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let question_mark = self.consume_any_token();
        let then_expression = self.parse_sequence_expression(flavor, pattern)?;
        let colon = self.expect(TokenKind::Colon, "':' after '? ...' in ternary expression")?;
        Ok(self.layout(
            SyntaxKind::UnresolvedTernaryExpr,
            &[Some(question_mark), Some(then_expression), Some(colon)],
        ))
    }

    fn parse_unresolved_is_expr(&mut self, is_keyword: TokenSpec) -> PResult<(Raw<'a>, Raw<'a>)> {
        let is_keyword = self.eat(is_keyword);
        let operator = self.layout(SyntaxKind::UnresolvedIsExpr, &[Some(is_keyword)]);
        Ok((operator, self.parse_type_expr()?))
    }

    pub(super) fn parse_unresolved_as_expr(
        &mut self,
        as_keyword: TokenSpec,
    ) -> PResult<(Raw<'a>, Raw<'a>)> {
        let as_keyword = self.eat(as_keyword);
        let mark = self.consume_if([TokenKind::PostfixQuestionMark, TokenKind::ExclamationMark]);
        let operator = self.layout(SyntaxKind::UnresolvedAsExpr, &[Some(as_keyword), mark]);
        Ok((operator, self.parse_type_expr()?))
    }

    fn parse_type_expr(&mut self) -> PResult<Raw<'a>> {
        let parsed_type = self.parse_type()?;
        Ok(self.layout(SyntaxKind::TypeExpr, &[Some(parsed_type)]))
    }

    fn parse_arrow_expr(&mut self) -> PResult<Raw<'a>> {
        let effect_specifiers = self.parse_type_effect_specifiers()?;
        let arrow = self.expect(TokenKind::Arrow, "'->'")?;
        if self.at_effect_specifier() {
            return self.error("effect specifiers must precede '->'");
        }
        Ok(self.layout(SyntaxKind::ArrowExpr, &[effect_specifiers, Some(arrow)]))
    }

    fn parse_sequence_expression_element(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        self.deeper(|parser| parser.parse_sequence_expression_element_inside(flavor, pattern))
    }

    fn parse_sequence_expression_element_inside(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        if (self.at((TokenKind::AtSign, Keyword::Inout))
            || self.can_parse_nonisolated_as_specifier_in_expression_context())
            && self.lookahead().can_parse_type()
        {
            return self.parse_type_expr();
        }
        if let Some(modifier) = self.find(EXPRESSION_MODIFIERS)
            && self.at_expression_modifier(modifier, flavor)
        {
            return self.parse_modified_expression(modifier, flavor, pattern);
        }
        self.parse_unary_expression(flavor, pattern)
    }

    fn at_expression_modifier(&self, modifier: TokenSpec, flavor: ExprFlavor) -> bool {
        match modifier.keyword {
            Some(Keyword::Await | Keyword::Try | Keyword::Repeat) => true,
            Some(Keyword::Unsafe) => {
                self.at_contextual_keyword_prefixed_syntax(flavor, true, false, false)
            }
            Some(Keyword::Any) if is_contextual_punctuator(self.peek(), "~") => true,
            _ => self.at_contextual_keyword_prefixed_syntax(flavor, false, true, false),
        }
    }

    fn parse_modified_expression(
        &mut self,
        modifier: TokenSpec,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let kind = match modifier.keyword {
            Some(Keyword::Any) => return self.parse_type_expr(),
            Some(Keyword::Repeat) => {
                let repeat_keyword = self.eat(modifier);
                let repetition_pattern = self.parse_expression(flavor, pattern)?;
                return Ok(self.layout(
                    SyntaxKind::PackExpansionExpr,
                    &[Some(repeat_keyword), Some(repetition_pattern)],
                ));
            }
            Some(Keyword::Try) => return self.parse_try_expression(modifier, flavor, pattern),
            Some(Keyword::Await) => SyntaxKind::AwaitExpr,
            Some(Keyword::Unsafe) => SyntaxKind::UnsafeExpr,
            Some(Keyword::Borrow) => SyntaxKind::BorrowExpr,
            Some(Keyword::Copy) => SyntaxKind::CopyExpr,
            Some(Keyword::Consume) => SyntaxKind::ConsumeExpr,
            _ => SyntaxKind::PackElementExpr,
        };
        let keyword = self.eat(modifier);
        let expression = self.parse_sequence_expression_element(flavor, pattern)?;
        Ok(self.layout(kind, &[Some(keyword), Some(expression)]))
    }

    fn parse_try_expression(
        &mut self,
        modifier: TokenSpec,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let try_keyword = self.eat(modifier);
        let mark = self.consume_if([TokenKind::ExclamationMark, TokenKind::PostfixQuestionMark]);
        let expression = self.parse_sequence_expression_element(flavor, pattern)?;
        Ok(self.layout(
            SyntaxKind::TryExpr,
            &[Some(try_keyword), mark, Some(expression)],
        ))
    }

    fn parse_unary_expression(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        self.deeper(|parser| parser.parse_unary_expression_inside(flavor, pattern))
    }

    fn parse_unary_expression_inside(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        if self.at(Keyword::If) {
            return self.parse_if_expression();
        }
        if self.at(Keyword::Switch) {
            return self.parse_switch_expression();
        }
        let kind = match self.current.kind {
            TokenKind::Backslash => return self.parse_key_path_expression(pattern),
            TokenKind::PrefixAmpersand => SyntaxKind::InOutExpr,
            TokenKind::PrefixOperator => SyntaxKind::PrefixOperatorExpr,
            _ => return self.parse_postfix_expression(flavor, pattern),
        };
        let operator = self.consume_any_token();
        let expression = self.parse_unary_expression(flavor, pattern)?;
        Ok(self.layout(kind, &[Some(operator), Some(expression)]))
    }

    fn parse_postfix_expression(
        &mut self,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let head = self.parse_primary_expression(pattern, flavor)?;
        self.parse_postfix_expression_suffix(head, flavor, pattern)
    }

    pub(super) fn parse_dotted_name(
        &mut self,
        previous: Option<Raw<'a>>,
    ) -> PResult<(Raw<'a>, Raw<'a>, Option<Raw<'a>>)> {
        let period = self.consume_member_period(previous)?;
        let index_or_self = if self.is_at_module_selector() {
            None
        } else {
            self.consume_if((TokenKind::IntegerLiteral, Keyword::SelfKw))
        };
        let decl_name = match index_or_self {
            Some(name) => self.plain_decl_reference(name),
            None => self.parse_decl_reference_expr(
                DeclNameOptions::KEYWORDS | DeclNameOptions::COMPOUND_NAMES,
            )?,
        };
        let generics = if self.can_parse_as_generic_argument_list() {
            Some(self.parse_generic_arguments()?)
        } else {
            None
        };
        Ok((period, decl_name, generics))
    }

    fn plain_decl_reference(&self, base_name: Raw<'a>) -> Raw<'a> {
        self.layout(
            SyntaxKind::DeclReferenceExpr,
            &[None, Some(base_name), None],
        )
    }

    fn parse_dotted_expression_suffix(&mut self, start: Option<Raw<'a>>) -> PResult<Raw<'a>> {
        let (period, decl_name, generics) = self.parse_dotted_name(start)?;
        let member_access = self.layout(
            SyntaxKind::MemberAccessExpr,
            &[start, Some(period), Some(decl_name)],
        );
        Ok(self.generic_specialization(member_access, generics))
    }

    fn generic_specialization(&self, expression: Raw<'a>, generics: Option<Raw<'a>>) -> Raw<'a> {
        match generics {
            Some(_) => self.layout(
                SyntaxKind::GenericSpecializationExpr,
                &[Some(expression), generics],
            ),
            None => expression,
        }
    }

    fn parse_if_config_expression_suffix(
        &mut self,
        start: Option<Raw<'a>>,
        flavor: ExprFlavor,
    ) -> PResult<Raw<'a>> {
        let config = self.parse_pound_if_directive(|parser| {
            let head = if parser.at(TokenKind::Period) {
                parser.parse_dotted_expression_suffix(None)?
            } else if parser.at(TokenKind::PoundIf) {
                parser.parse_if_config_expression_suffix(None, flavor)?
            } else {
                return Ok(None);
            };
            parser
                .parse_postfix_expression_suffix(head, flavor, PatternContext::None)
                .map(Some)
        })?;
        Ok(self.layout(SyntaxKind::PostfixIfConfigExpr, &[start, Some(config)]))
    }

    pub(super) fn parse_postfix_expression_suffix(
        &mut self,
        start: Raw<'a>,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let mut leading = start;
        while !(flavor == ExprFlavor::PoundIfDirective && self.at_start_of_line()) {
            leading = if self.at(TokenKind::Period) {
                self.parse_dotted_expression_suffix(Some(leading))?
            } else if self.at(TokenSpec::from(TokenKind::LeftParen).on_same_line()) {
                self.parse_call_suffix(leading, flavor, pattern)?
            } else if self.at(TokenSpec::from(TokenKind::LeftSquare).on_same_line()) {
                self.parse_subscript_suffix(leading, flavor, pattern)?
            } else if self.at(TokenKind::LeftBrace) {
                if !supports_trailing_closure(leading.kind)
                    || !self.at_valid_trailing_closure(flavor)
                {
                    break;
                }
                let call = self.parse_trailing_closure_suffix(leading)?;
                if self.at(TokenKind::LeftBrace) {
                    return Ok(call);
                }
                call
            } else if let Some(kind) = postfix_operator_expression_kind(self.current.kind) {
                let operator = self.consume_any_token();
                self.layout(kind, &[Some(leading), Some(operator)])
            } else if self.at(TokenKind::PoundIf) && self.at_start_of_postfix_if_config() {
                self.parse_if_config_expression_suffix(Some(leading), flavor)?
            } else {
                break;
            };
        }
        Ok(leading)
    }

    fn parse_call_suffix(
        &mut self,
        called_expression: Raw<'a>,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let left_paren = self.consume_any_token();
        let arguments =
            self.parse_argument_list_elements(pattern, flavor.call_argument_flavor(), true)?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end function call")?;
        let (trailing_closure, additional_trailing_closures) =
            self.parse_trailing_closures_if_present(flavor)?;
        let arguments = self.collection(SyntaxKind::LabeledExprList, &arguments);
        Ok(self.layout(
            SyntaxKind::FunctionCallExpr,
            &[
                Some(called_expression),
                Some(left_paren),
                Some(arguments),
                Some(right_paren),
                trailing_closure,
                Some(additional_trailing_closures),
            ],
        ))
    }

    fn parse_subscript_suffix(
        &mut self,
        called_expression: Raw<'a>,
        flavor: ExprFlavor,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let [left_square, arguments, right_square] = self.parse_subscript_arguments(pattern)?;
        let (trailing_closure, additional_trailing_closures) =
            self.parse_trailing_closures_if_present(flavor)?;
        Ok(self.layout(
            SyntaxKind::SubscriptCallExpr,
            &[
                Some(called_expression),
                Some(left_square),
                Some(arguments),
                Some(right_square),
                trailing_closure,
                Some(additional_trailing_closures),
            ],
        ))
    }

    pub(super) fn parse_subscript_arguments(
        &mut self,
        pattern: PatternContext,
    ) -> PResult<[Raw<'a>; 3]> {
        let left_square = self.expect(TokenKind::LeftSquare, "'['")?;
        let arguments = if self.at(TokenKind::RightSquare) {
            Vec::new()
        } else {
            self.parse_argument_list_elements(pattern, ExprFlavor::Basic, true)?
        };
        let right_square = self.expect(TokenKind::RightSquare, "']' to end subscript")?;
        let arguments = self.collection(SyntaxKind::LabeledExprList, &arguments);
        Ok([left_square, arguments, right_square])
    }

    fn parse_trailing_closure_suffix(&mut self, called_expression: Raw<'a>) -> PResult<Raw<'a>> {
        let arguments = self.collection(SyntaxKind::LabeledExprList, &[]);
        let (closure, additional_trailing_closures) = self.parse_trailing_closures()?;
        Ok(self.layout(
            SyntaxKind::FunctionCallExpr,
            &[
                Some(called_expression),
                None,
                Some(arguments),
                None,
                Some(closure),
                Some(additional_trailing_closures),
            ],
        ))
    }

    pub(super) fn parse_primary_expression(
        &mut self,
        pattern: PatternContext,
        flavor: ExprFlavor,
    ) -> PResult<Raw<'a>> {
        if self.is_at_module_selector() && !self.at(TokenKind::Identifier) {
            return self.parse_identifier_expression(flavor);
        }
        match self.current.kind {
            TokenKind::IntegerLiteral => Ok(self.consume_as(SyntaxKind::IntegerLiteralExpr)),
            TokenKind::FloatLiteral => Ok(self.consume_as(SyntaxKind::FloatLiteralExpr)),
            TokenKind::RawStringPoundDelimiter
            | TokenKind::StringQuote
            | TokenKind::MultilineStringQuote => self.parse_string_literal(),
            TokenKind::RegexPoundDelimiter | TokenKind::RegexSlash => self.parse_regex_literal(),
            TokenKind::DollarIdentifier => {
                let name = self.consume_any_token();
                Ok(self.plain_decl_reference(name))
            }
            TokenKind::Wildcard => Ok(self.consume_as(SyntaxKind::DiscardAssignmentExpr)),
            TokenKind::Pound => self.parse_macro_expansion_expr(pattern, flavor),
            TokenKind::PoundAvailable | TokenKind::PoundUnavailable => {
                self.error("availability conditions are only allowed in a condition")
            }
            TokenKind::LeftBrace => self.parse_closure_expression(),
            TokenKind::Period => self.parse_implicit_member_expression(),
            TokenKind::LeftParen => self.parse_tuple_expression(pattern),
            TokenKind::LeftSquare => self.parse_collection_literal(),
            _ => self.parse_named_or_keyword_expression(pattern, flavor),
        }
    }

    fn consume_as(&mut self, kind: SyntaxKind) -> Raw<'a> {
        let token = self.consume_any_token();
        self.layout(kind, &[Some(token)])
    }

    fn parse_named_or_keyword_expression(
        &mut self,
        pattern: PatternContext,
        flavor: ExprFlavor,
    ) -> PResult<Raw<'a>> {
        if self.at((
            TokenKind::Identifier,
            [
                Keyword::SelfKw,
                Keyword::Init,
                Keyword::Deinit,
                Keyword::Subscript,
            ],
        )) {
            if pattern == PatternContext::BindingIntroducer && self.is_in_binding_pattern_position()
            {
                let pattern = self.consume_as(SyntaxKind::IdentifierPattern);
                return Ok(self.layout(SyntaxKind::PatternExpr, &[Some(pattern)]));
            }
            return self.parse_identifier_expression(flavor);
        }
        match self.current.keyword {
            Some(Keyword::CapSelf) => self.parse_identifier_expression(flavor),
            Some(Keyword::CapAny) => {
                let any_type = self.parse_any_type()?;
                Ok(self.layout(SyntaxKind::TypeExpr, &[Some(any_type)]))
            }
            Some(Keyword::Nil) => Ok(self.consume_as(SyntaxKind::NilLiteralExpr)),
            Some(Keyword::True | Keyword::False) => {
                Ok(self.consume_as(SyntaxKind::BooleanLiteralExpr))
            }
            Some(Keyword::Super) => Ok(self.consume_as(SyntaxKind::SuperExpr)),
            _ => self.expected("expression"),
        }
    }

    fn parse_implicit_member_expression(&mut self) -> PResult<Raw<'a>> {
        let period = self.consume_any_token();
        let decl_name = self.parse_decl_reference_expr(
            DeclNameOptions::KEYWORDS | DeclNameOptions::COMPOUND_NAMES,
        )?;
        Ok(self.layout(
            SyntaxKind::MemberAccessExpr,
            &[None, Some(period), Some(decl_name)],
        ))
    }

    fn parse_identifier_expression(&mut self, flavor: ExprFlavor) -> PResult<Raw<'a>> {
        let mut options = DeclNameOptions::COMPOUND_NAMES;
        if flavor == ExprFlavor::AttributeArguments {
            options = options | DeclNameOptions::KEYWORDS_USING_SPECIAL_NAMES;
        }
        let decl_name = self.parse_decl_reference_expr(options)?;
        let generics = if self.can_parse_as_generic_argument_list() {
            Some(self.parse_generic_arguments()?)
        } else {
            None
        };
        Ok(self.generic_specialization(decl_name, generics))
    }

    pub(super) fn parse_macro_expansion_expr(
        &mut self,
        pattern: PatternContext,
        flavor: ExprFlavor,
    ) -> PResult<Raw<'a>> {
        if self.current.trailing_len > 0 || self.peek().leading_len > 0 {
            return self.error("extraneous whitespace after '#' is not permitted");
        }
        let pound = self.expect(TokenKind::Pound, "'#'")?;
        let module_selector = self.parse_module_selector_if_present()?;
        let macro_name = self.expect_identifier(false, true)?;
        let generics = if self.can_parse_as_generic_argument_list() {
            Some(self.parse_generic_arguments()?)
        } else {
            None
        };
        let left_paren = self.consume_if(TokenSpec::from(TokenKind::LeftParen).on_same_line());
        let mut arguments = Vec::new();
        let mut right_paren = None;
        if left_paren.is_some() {
            arguments = self.parse_argument_list_elements(pattern, ExprFlavor::Basic, true)?;
            right_paren = Some(self.expect(TokenKind::RightParen, "')' to end macro expansion")?);
        }
        let (trailing_closure, additional_trailing_closures) =
            self.parse_trailing_closures_if_present(flavor)?;
        let arguments = self.collection(SyntaxKind::LabeledExprList, &arguments);
        Ok(self.layout(
            SyntaxKind::MacroExpansionExpr,
            &[
                Some(pound),
                module_selector,
                Some(macro_name),
                generics,
                left_paren,
                Some(arguments),
                right_paren,
                trailing_closure,
                Some(additional_trailing_closures),
            ],
        ))
    }

    fn parse_regex_literal(&mut self) -> PResult<Raw<'a>> {
        let opening_pounds = self.consume_if(TokenKind::RegexPoundDelimiter);
        let opening_slash = self.expect(TokenKind::RegexSlash, "'/' to start regex literal")?;
        let regex =
            self.expect_without_leading_trivia(TokenKind::RegexLiteralPattern, "regex literal")?;
        let closing_slash =
            self.expect_without_leading_trivia(TokenKind::RegexSlash, "'/' to end regex literal")?;
        let closing_pounds =
            self.parse_pound_delimiter(TokenKind::RegexPoundDelimiter, opening_pounds)?;
        Ok(self.layout(
            SyntaxKind::RegexLiteralExpr,
            &[
                opening_pounds,
                Some(opening_slash),
                Some(regex),
                Some(closing_slash),
                closing_pounds,
            ],
        ))
    }

    fn parse_tuple_expression(&mut self, pattern: PatternContext) -> PResult<Raw<'a>> {
        let left_paren = self.consume_any_token();
        let elements = self.parse_argument_list_elements(pattern, ExprFlavor::Basic, true)?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end tuple")?;
        let elements = self.collection(SyntaxKind::LabeledExprList, &elements);
        Ok(self.layout(
            SyntaxKind::TupleExpr,
            &[Some(left_paren), Some(elements), Some(right_paren)],
        ))
    }

    fn parse_collection_literal(&mut self) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let left_square = self.consume_any_token();
        if self.is_at_start_of_inline_array_type_body() {
            let array_type = self.parse_inline_array_type(left_square)?;
            return Ok(self.layout(SyntaxKind::TypeExpr, &[Some(array_type)]));
        }
        if let Some((colon, right_square)) =
            self.consume_if_followed_by(TokenKind::Colon, TokenKind::RightSquare)
        {
            return Ok(self.layout(
                SyntaxKind::DictionaryExpr,
                &[Some(left_square), Some(colon), Some(right_square)],
            ));
        }
        let mut elements = Vec::new();
        let mut is_dictionary = false;
        let mut keep_going = true;
        while keep_going && !self.at(TokenKind::RightSquare) {
            let element = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
            if elements.is_empty() {
                is_dictionary = self.at(TokenKind::Colon);
            }
            let mut children = vec![Some(element)];
            if is_dictionary {
                children.push(Some(self.expect(TokenKind::Colon, "':' in dictionary")?));
                let value = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
                children.push(Some(value));
            }
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            children.push(trailing_comma);
            let kind = if is_dictionary {
                SyntaxKind::DictionaryElement
            } else {
                SyntaxKind::ArrayElement
            };
            elements.push(self.layout(kind, &children));
        }
        let right_square = self.expect(TokenKind::RightSquare, "']' to end collection literal")?;
        let (kind, list_kind) = if is_dictionary {
            (
                SyntaxKind::DictionaryExpr,
                SyntaxKind::DictionaryElementList,
            )
        } else {
            (SyntaxKind::ArrayExpr, SyntaxKind::ArrayElementList)
        };
        let elements = self.collection(list_kind, &elements);
        Ok(self.layout(
            kind,
            &[Some(left_square), Some(elements), Some(right_square)],
        ))
    }

    pub(super) fn parse_initializer_clause(&mut self) -> PResult<Raw<'a>> {
        let equal = self.expect(TokenKind::Equal, "'='")?;
        let value = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
        Ok(self.layout(SyntaxKind::InitializerClause, &[Some(equal), Some(value)]))
    }

    fn at_binary_operator_argument(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.consume_module_selector_tokens_if_present();
        lookahead.at(TokenKind::BinaryOperator)
            && lookahead.peek_at([
                TokenKind::Comma,
                TokenKind::RightParen,
                TokenKind::RightSquare,
            ])
    }

    pub(super) fn parse_argument_list_elements(
        &mut self,
        pattern: PatternContext,
        flavor: ExprFlavor,
        allow_trailing_comma: bool,
    ) -> PResult<Vec<Raw<'a>>> {
        self.check_nesting()?;
        let mut elements = Vec::new();
        if self.at(TokenKind::RightParen) {
            return Ok(elements);
        }
        loop {
            let (label, colon) = if self.at_argument_label(true) && self.peek_at(TokenKind::Colon) {
                let label = self.parse_argument_label()?;
                (Some(label), Some(self.consume_any_token()))
            } else {
                (None, None)
            };
            let expression = if self.at_binary_operator_argument() {
                self.parse_decl_reference_expr(DeclNameOptions::OPERATORS)?
            } else {
                self.parse_expression(flavor, pattern)?
            };
            let trailing_comma = self.consume_if(TokenKind::Comma);
            elements.push(self.layout(
                SyntaxKind::LabeledExpr,
                &[label, colon, Some(expression), trailing_comma],
            ));
            let at_terminator =
                allow_trailing_comma && self.at([TokenKind::RightParen, TokenKind::RightSquare]);
            if trailing_comma.is_none() || at_terminator {
                return Ok(elements);
            }
        }
    }
}

const fn supports_trailing_closure(kind: SyntaxKind) -> bool {
    !matches!(
        kind,
        SyntaxKind::BooleanLiteralExpr
            | SyntaxKind::FloatLiteralExpr
            | SyntaxKind::IntegerLiteralExpr
            | SyntaxKind::NilLiteralExpr
            | SyntaxKind::RegexLiteralExpr
            | SyntaxKind::StringLiteralExpr
    )
}

const fn postfix_operator_expression_kind(token: TokenKind) -> Option<SyntaxKind> {
    match token {
        TokenKind::PostfixQuestionMark => Some(SyntaxKind::OptionalChainingExpr),
        TokenKind::ExclamationMark => Some(SyntaxKind::ForceUnwrapExpr),
        TokenKind::PostfixOperator => Some(SyntaxKind::PostfixOperatorExpr),
        _ => None,
    }
}
