use super::arrange::{ArgumentList, is_compact_single_function_call_argument};
use super::contextual::called_expression;
use super::emit::is_escaped_break;
use super::ignore::should_formatter_ignore;
use super::stacking::{
    is_assigning_operator, is_groupable_right_hand_side, keyword_modified_expression,
    outermost_enclosing_node, should_require_whitespace,
};
use super::{CONTINUATION, LAST_RESORT, LOOSE_CLOSE, TokenStreamCreator};
use crate::format::config::MultilineStringReflowBehavior;
use crate::format::context::Repair;
use crate::format::convenience::{
    has_any_preceding_comment, has_preceding_line_comment, multiline_string_continuation,
};
use crate::format::token::{BreakKind, GroupBreakStyle, NewlineBehavior, Token};
use crate::syntax::*;

impl<'a> TokenStreamCreator<'a> {
    pub fn arrange_inconsistent_delimiters(
        &mut self,
        left: TokenSyntax<'a>,
        right: TokenSyntax<'a>,
    ) {
        self.arrange_delimiters(left, right, GroupBreakStyle::Inconsistent);
    }

    pub fn visit_decl_name_arguments(&mut self, node: DeclNameArgumentsSyntax<'a>) {
        let consistency = self.argument_list_consistency();
        self.after(
            node.left_paren(),
            &[Token::brk(BreakKind::OPEN, 0), Token::Open(consistency)],
        );
        self.before(
            node.right_paren(),
            &[Token::brk(LOOSE_CLOSE, 0), Token::Close],
        );
        self.insert_tokens(&[Token::brk(BreakKind::Same, 0)], node.arguments());
    }

    pub fn visit_tuple_expr(&mut self, node: TupleExprSyntax<'a>) {
        let (left_paren, right_paren) = (node.left_paren(), node.right_paren());
        let elements = node.elements();
        if elements.len() == 1 {
            self.after(left_paren, &[Token::OPEN]);
            self.before(right_paren, &[Token::Close]);
            self.closing_delimiter_tokens.insert(right_paren.id());

            let is_followed_by_line_comment = left_paren
                .next_token()
                .is_some_and(|token| has_preceding_line_comment(*token));
            if is_followed_by_line_comment {
                self.after(left_paren, &[Token::brk(BreakKind::Continue, 0)]);
            }
        } else if elements.len() > 1 {
            self.arrange_inconsistent_delimiters(left_paren, right_paren);
            self.insert_tokens(&[Token::brk(BreakKind::Same, 1)], elements);
            for element in elements.iter() {
                self.arrange_as_tuple_expr_element(element);
            }
        }
    }

    pub fn visit_labeled_expr_list(&mut self, node: LabeledExprListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            LabeledExprSyntax::trailing_comma,
            |last| *last.expression(),
            false,
        );
    }

    fn arrange_as_tuple_expr_element(&mut self, node: LabeledExprSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.after(node.colon(), &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
        self.mark_closing_delimiter(node.trailing_comma());
    }

    pub fn visit_array_expr(&mut self, node: ArrayExprSyntax<'a>) {
        let right_square = node.right_square();
        if !node.elements().is_empty() || has_any_preceding_comment(*right_square) {
            self.arrange_inconsistent_delimiters(node.left_square(), right_square);
        }
    }

    pub fn visit_array_element_list(&mut self, node: ArrayElementListSyntax<'a>) {
        self.insert_tokens(&[Token::brk(BreakKind::Same, 1)], node);

        for element in node.iter() {
            self.before(element.first_token(), &[Token::OPEN]);
            self.after(element.last_token(), &[Token::Close]);
            self.mark_closing_delimiter(element.trailing_comma());
        }

        self.mark_comma_delimited_region(
            node,
            ArrayElementSyntax::trailing_comma,
            |last| *last.expression(),
            true,
        );
    }

    pub fn visit_dictionary_expr(&mut self, node: DictionaryExprSyntax<'a>) {
        let right_square = node.right_square();
        let content = node.content();
        let has_elements = content
            .as_::<DictionaryElementListSyntax<'a>>()
            .is_some_and(|elements| !elements.is_empty());
        if has_elements
            || has_any_preceding_comment(content)
            || has_any_preceding_comment(*right_square)
        {
            self.arrange_inconsistent_delimiters(node.left_square(), right_square);
        }
    }

    pub fn visit_dictionary_element_list(&mut self, node: DictionaryElementListSyntax<'a>) {
        self.insert_tokens(&[Token::brk(BreakKind::Same, 1)], node);

        for element in node.iter() {
            self.before(element.first_token(), &[Token::OPEN]);
            self.after(element.colon(), &[Token::BREAK]);
            self.after(element.last_token(), &[Token::Close]);
            self.mark_closing_delimiter(element.trailing_comma());
        }

        self.mark_comma_delimited_region(
            node,
            DictionaryElementSyntax::trailing_comma,
            |last| *last,
            true,
        );
    }

    pub fn visit_function_call_expr(&mut self, node: FunctionCallExprSyntax<'a>) {
        self.pre_visit_inserting_contextual_breaks(ExprSyntax::cast_unchecked(*node));

        let trailing_closure = node.trailing_closure();
        let additional_trailing_closures = node.additional_trailing_closures();
        if !additional_trailing_closures.is_empty() {
            self.forced_breaking_closures
                .extend(trailing_closure.map(|closure| closure.id()));
            for additional in additional_trailing_closures.iter() {
                self.forced_breaking_closures
                    .insert(additional.closure().id());
            }
        }

        if let Some((base, name)) = called_member_of_reference(node.called_expression())
            && !follows_modifying_keyword(base)
        {
            self.before(base.first_token(), &[Token::OPEN]);
            self.after(name, &[Token::Close]);
        }

        let arguments = node.arguments();
        let break_before_right_paren = (trailing_closure.is_some()
            && !is_compact_single_function_call_argument(arguments))
            || must_break_before_closing_delimiter(*node, arguments);

        self.arrange_trailing_closure(trailing_closure);
        self.arrange_function_call_argument_list(&ArgumentList {
            left_delimiter: node.left_paren(),
            arguments,
            right_delimiter: node.right_paren(),
            forces_break_before_right_delimiter: break_before_right_paren,
        });
    }

    pub fn visit_multiple_trailing_closure_element(
        &mut self,
        node: MultipleTrailingClosureElementSyntax<'a>,
    ) {
        self.before(node.label(), &[Token::SPACE]);
        self.after(node.colon(), &[Token::SPACE]);
    }

    pub fn visit_closure_expr(&mut self, node: ClosureExprSyntax<'a>) {
        let statement_count = node.statements().len();
        let newline_behavior =
            if self.forced_breaking_closures.remove(&node.id()) || statement_count > 1 {
                NewlineBehavior::SOFT
            } else {
                NewlineBehavior::ELECTIVE
            };

        let Some(signature) = node.signature() else {
            self.arrange_braces_and_contents(node, false, newline_behavior);
            return;
        };
        self.after(node.left_brace(), &[Token::brk(BreakKind::OPEN, 1)]);
        self.after(
            signature.in_keyword(),
            &[Token::Break {
                kind: BreakKind::Same,
                size: usize::from(statement_count > 0),
                newlines: newline_behavior,
            }],
        );
        self.before(node.right_brace(), &[Token::brk(BreakKind::CLOSE, 1)]);
    }

    pub fn visit_closure_shorthand_parameter(&mut self, node: ClosureShorthandParameterSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_closure_signature(&mut self, node: ClosureSignatureSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);

        let suppress_final_break = node.parameter_clause().is_none() && node.capture().is_none();
        self.arrange_attributes(
            node.attributes(),
            suppress_final_break,
            &Token::brk(BreakKind::Same, 1),
            true,
        );

        if let Some(parameter_clause) = node.parameter_clause() {
            let right_square = node.capture().map(|capture| capture.right_square());
            self.after(right_square, &[Token::brk(BreakKind::Same, 1)]);
            self.arrange_closure_signature_parameters(node, parameter_clause);
        }

        let arrow = node.return_clause().map(|clause| clause.arrow());
        self.before(arrow, &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
        self.before(node.in_keyword(), &[Token::brk(BreakKind::Same, 1)]);
    }

    fn arrange_closure_signature_parameters(
        &mut self,
        node: ClosureSignatureSyntax<'a>,
        parameter_clause: Syntax<'a>,
    ) {
        let Some(clause) = parameter_clause.as_::<ClosureParameterClauseSyntax<'a>>() else {
            let consistency = self.argument_list_consistency();
            self.before(parameter_clause.first_token(), &[Token::Open(consistency)]);
            self.after(parameter_clause.last_token(), &[Token::Close]);
            return;
        };
        let keep_output_together = !clause.parameters().is_empty()
            && self.config.prioritize_keeping_function_output_together;
        if keep_output_together {
            self.before(node.in_keyword(), &[Token::Close]);
        } else {
            self.before(clause.first_token(), &[Token::OPEN]);
            self.after(clause.last_token(), &[Token::Close]);
        }
        self.arrange_parameter_clause(
            clause.left_paren(),
            clause.parameters(),
            clause.right_paren(),
            true,
        );
    }

    pub fn visit_closure_capture_clause(&mut self, node: ClosureCaptureClauseSyntax<'a>) {
        self.arrange_inconsistent_delimiters(node.left_square(), node.right_square());
    }

    pub fn visit_closure_capture_list(&mut self, node: ClosureCaptureListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            ClosureCaptureSyntax::trailing_comma,
            |last| match last.initializer() {
                Some(initializer) => *initializer,
                None => *last.name(),
            },
            false,
        );
    }

    pub fn visit_closure_capture(&mut self, node: ClosureCaptureSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        let last_specifier_token = node
            .specifier()
            .and_then(|specifier| specifier.last_token());
        self.after(last_specifier_token, &[Token::BREAK]);
        match node.trailing_comma() {
            Some(trailing_comma) => {
                self.before(trailing_comma, &[Token::Close]);
                self.after(trailing_comma, &[Token::brk(BreakKind::Same, 1)]);
            }
            None => self.after(node.last_token(), &[Token::Close]),
        }
    }

    pub fn visit_subscript_call_expr(&mut self, node: SubscriptCallExprSyntax<'a>) {
        self.pre_visit_inserting_contextual_breaks(ExprSyntax::cast_unchecked(*node));

        if let Some((base, name)) = called_member_of_reference(node.called_expression()) {
            self.before(base.first_token(), &[Token::OPEN]);
            self.after(name, &[Token::Close]);
        }

        let arguments = node.arguments();
        let trailing_closure = node.trailing_closure();
        let break_before_right_bracket =
            trailing_closure.is_some() || must_break_before_closing_delimiter(*node, arguments);

        self.arrange_trailing_closure(trailing_closure);
        self.arrange_function_call_argument_list(&ArgumentList {
            left_delimiter: Some(node.left_square()),
            arguments,
            right_delimiter: Some(node.right_square()),
            forces_break_before_right_delimiter: break_before_right_bracket,
        });
    }

    pub fn visit_macro_expansion_expr(&mut self, node: MacroExpansionExprSyntax<'a>) {
        let arguments = node.arguments();
        let trailing_closure = node.trailing_closure();
        let break_before_right_paren = (trailing_closure.is_some()
            && !is_compact_single_function_call_argument(arguments))
            || must_break_before_closing_delimiter(*node, arguments);

        self.arrange_trailing_closure(trailing_closure);
        self.arrange_function_call_argument_list(&ArgumentList {
            left_delimiter: node.left_paren(),
            arguments,
            right_delimiter: node.right_paren(),
            forces_break_before_right_delimiter: break_before_right_paren,
        });
    }

    pub fn visit_closure_parameter_clause(&mut self, node: ClosureParameterClauseSyntax<'a>) {
        let has_parameters = !node.parameters().is_empty();
        if has_parameters && self.config.prioritize_keeping_function_output_together {
            self.before(node.right_paren(), &[Token::OPEN]);
        }
    }

    pub fn visit_closure_parameter(&mut self, node: ClosureParameterSyntax<'a>) {
        self.arrange_parameter(
            *node,
            Some(node.attributes()),
            node.second_name(),
            node.colon(),
            node.trailing_comma(),
        );
    }

    pub fn visit_try_expr(&mut self, node: TryExprSyntax<'a>) {
        self.arrange_keyword_modified_expr(
            *node,
            node.try_keyword(),
            node.expression(),
            Token::break_newlines(BreakKind::Continue, LAST_RESORT),
        );
    }

    pub fn visit_await_expr(&mut self, node: AwaitExprSyntax<'a>) {
        self.arrange_keyword_modified_expr(
            *node,
            node.await_keyword(),
            node.expression(),
            Token::break_newlines(BreakKind::Continue, LAST_RESORT),
        );
    }

    pub fn visit_unsafe_expr(&mut self, node: UnsafeExprSyntax<'a>) {
        self.arrange_keyword_modified_expr(
            *node,
            node.unsafe_keyword(),
            node.expression(),
            Token::SPACE,
        );
    }

    fn arrange_keyword_modified_expr(
        &mut self,
        node: Syntax<'a>,
        keyword: TokenSyntax<'a>,
        expression: ExprSyntax<'a>,
        separator: Token<'a>,
    ) {
        self.before(expression.first_token(), &[separator]);

        let is_nested = node
            .parent()
            .is_some_and(|parent| keyword_modified_expression(parent).is_some());
        if !is_nested
            && let Some(anchor_token) = connecting_token_for_keyword_modified_expr(expression)
        {
            self.before(keyword, &[Token::OPEN]);
            self.after(anchor_token, &[Token::Close]);
        }
    }

    pub fn visit_key_path_expr(&mut self, node: KeyPathExprSyntax<'a>) {
        self.before(node.backslash(), &[Token::OPEN]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_key_path_component(&mut self, node: KeyPathComponentSyntax<'a>) {
        let is_first_without_root = node
            .parent()
            .and_then(Syntax::parent)
            .and_then(|parent| parent.as_::<KeyPathExprSyntax<'a>>())
            .is_some_and(|key_path| {
                key_path.root().is_none()
                    && key_path
                        .components()
                        .first()
                        .is_some_and(|first| first.id() == node.id())
            });
        if !is_first_without_root {
            self.before(node.period(), &[Token::brk(BreakKind::Continue, 0)]);
        }
    }

    pub fn visit_key_path_subscript_component(
        &mut self,
        node: KeyPathSubscriptComponentSyntax<'a>,
    ) {
        let break_before_right_paren = match node.parent() {
            Some(component) if component.is::<KeyPathComponentSyntax<'a>>() => {
                component.next_sibling().is_some()
            }
            _ => !is_compact_single_function_call_argument(node.arguments()),
        };
        self.arrange_function_call_argument_list(&ArgumentList {
            left_delimiter: Some(node.left_square()),
            arguments: node.arguments(),
            right_delimiter: Some(node.right_square()),
            forces_break_before_right_delimiter: break_before_right_paren,
        });
    }

    pub fn visit_ternary_expr(&mut self, node: TernaryExprSyntax<'a>) {
        self.before(
            node.question_mark(),
            &[Token::brk(CONTINUATION, 1), Token::OPEN],
        );
        self.after(node.question_mark(), &[Token::SPACE]);
        self.before(
            node.colon(),
            &[
                Token::brk(LOOSE_CLOSE, 0),
                Token::brk(CONTINUATION, 1),
                Token::OPEN,
            ],
        );
        self.after(node.colon(), &[Token::SPACE]);

        let else_expression = *node.else_expression();
        let scope = outermost_enclosing_node(&self.closing_delimiter_tokens, else_expression)
            .unwrap_or(else_expression);
        self.after(
            scope.last_token(),
            &[Token::brk(LOOSE_CLOSE, 0), Token::Close, Token::Close],
        );
    }

    pub fn visit_infix_operator_expr(&mut self, node: InfixOperatorExprSyntax<'a>) {
        let operator = node.operator();
        if operator.is::<ArrowExprSyntax<'a>>() {
            return;
        }
        let right_operand = node.right_operand();
        self.maybe_group_around_subexpression(right_operand, operator);
        let stands_next_to_a_comment =
            self.repairs.contains(&Repair::KeepRanges) && touches_a_comment(operator);
        if !should_require_whitespace(operator, self.config) && !stands_next_to_a_comment {
            return;
        }
        if is_assigning_operator(operator) {
            self.arrange_assignment(operator, right_operand);
            self.before(operator.first_token(), &[Token::SPACE]);
        } else {
            self.arrange_binary_operation(operator, right_operand);
            self.after(operator.last_token(), &[Token::SPACE]);
        }
    }

    fn arrange_assignment(&mut self, operator: ExprSyntax<'a>, right_operand: ExprSyntax<'a>) {
        let stacked = self.stacked_indentation_behavior(Some(operator), right_operand);
        let mut before_tokens = match stacked {
            Some(stacked) => {
                self.after(
                    stacked.unindenting_node.last_token(),
                    &stacked.close_tokens(),
                );
                stacked.open_tokens()
            }
            None => vec![Token::BREAK],
        };

        if is_groupable_right_hand_side(right_operand) {
            before_tokens.push(Token::OPEN);
            self.after(right_operand.last_token(), &[Token::Close]);
        }

        self.after(operator.last_token(), &before_tokens);
    }

    fn arrange_binary_operation(
        &mut self,
        operator: ExprSyntax<'a>,
        right_operand: ExprSyntax<'a>,
    ) {
        let Some(stacked) = self.stacked_indentation_behavior(Some(operator), right_operand) else {
            self.before(operator.first_token(), &[Token::BREAK]);
            return;
        };
        self.before(operator.first_token(), &stacked.open_tokens());
        let mut close_break_tokens = stacked.close_tokens();
        if stacked.should_reset {
            close_break_tokens.insert(0, Token::brk(BreakKind::Reset, 0));
        }
        self.after(stacked.unindenting_node.last_token(), &close_break_tokens);
    }

    fn maybe_group_around_subexpression(
        &mut self,
        expression: ExprSyntax<'a>,
        operator: ExprSyntax<'a>,
    ) {
        let should_group = match expression.kind() {
            SyntaxKind::MemberAccessExpr | SyntaxKind::SubscriptCallExpr => true,
            SyntaxKind::FunctionCallExpr => !is_assigning_operator(operator),
            _ => false,
        };
        if should_group {
            self.before(expression.first_token(), &[Token::OPEN]);
            self.after(expression.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_as_expr(&mut self, node: AsExprSyntax<'a>) {
        self.arrange_cast(*node, node.as_keyword(), node.type_());
    }

    pub fn visit_is_expr(&mut self, node: IsExprSyntax<'a>) {
        self.arrange_cast(*node, node.is_keyword(), node.type_());
    }

    fn arrange_cast(&mut self, node: Syntax<'a>, keyword: TokenSyntax<'a>, type_: TypeSyntax<'a>) {
        self.before(keyword, &[Token::BREAK, Token::OPEN]);
        self.before(type_.first_token(), &[Token::SPACE]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_arrow_expr(&mut self, node: ArrowExprSyntax<'a>) {
        self.before(node.arrow(), &[Token::BREAK]);
        self.after(node.arrow(), &[Token::SPACE]);
    }

    pub fn visit_pack_element_expr(&mut self, node: PackElementExprSyntax<'a>) {
        self.after(node.each_keyword(), &[Token::SPACE]);
    }

    pub fn visit_pack_expansion_expr(&mut self, node: PackExpansionExprSyntax<'a>) {
        self.after(node.repeat_keyword(), &[Token::BREAK]);
    }

    pub fn visit_borrow_expr(&mut self, node: BorrowExprSyntax<'a>) {
        self.after(node.borrow_keyword(), &[Token::SPACE]);
    }

    pub fn visit_consume_expr(&mut self, node: ConsumeExprSyntax<'a>) {
        self.after(node.consume_keyword(), &[Token::SPACE]);
    }

    pub fn visit_copy_expr(&mut self, node: CopyExprSyntax<'a>) {
        self.after(node.copy_keyword(), &[Token::SPACE]);
    }

    pub fn visit_expression_segment(
        &mut self,
        node: ExpressionSegmentSyntax<'a>,
    ) -> VisitorContinueKind {
        let text = node.arena().str(&node.description());
        if self.repairs.contains(&Repair::IndentInterpolations)
            && let Some(literal) = enclosing_multiline_string(*node)
        {
            self.append_indented_lines(literal, text);
        } else {
            self.append_token(Token::Syntax(text));
        }
        VisitorContinueKind::SkipChildren
    }

    fn append_indented_lines(&mut self, literal: StringLiteralExprSyntax<'a>, text: &'a str) {
        let break_kind = self.multiline_string_break_kind(literal);
        let indentation = trivia_text(literal.closing_quote().leading_trivia());
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                self.append_token(Token::break_newlines(break_kind, NewlineBehavior::HARD));
            }
            let line = line.strip_prefix(&indentation).unwrap_or(line);
            if !line.is_empty() {
                self.append_token(Token::Syntax(line));
            }
        }
    }

    pub fn visit_string_literal_expr(
        &mut self,
        node: StringLiteralExprSyntax<'a>,
    ) -> VisitorContinueKind {
        if node.opening_quote().token_kind() != TokenKind::MultilineStringQuote {
            return VisitorContinueKind::VisitChildren;
        }
        let break_kind = self.multiline_string_break_kind(node);
        let closing_quote = node.closing_quote();
        self.arrange_multiline_string_quotes(
            node.opening_quote(),
            node.segments(),
            closing_quote,
            break_kind,
        );
        if should_formatter_ignore(*node) {
            self.append_formatter_ignored(*node);
            self.append_trailing_trivia(closing_quote);
            self.append_after_tokens_and_trailing_comments(closing_quote);
            return VisitorContinueKind::SkipChildren;
        }
        VisitorContinueKind::VisitChildren
    }

    pub fn visit_simple_string_literal_expr(&mut self, node: SimpleStringLiteralExprSyntax<'a>) {
        if node.opening_quote().token_kind() == TokenKind::MultilineStringQuote {
            self.arrange_multiline_string_quotes(
                node.opening_quote(),
                node.segments(),
                node.closing_quote(),
                BreakKind::Same,
            );
        }
    }

    fn multiline_string_break_kind(&self, node: StringLiteralExprSyntax<'a>) -> BreakKind {
        self.pending_multiline_string_break_kinds
            .get(&node.id())
            .copied()
            .unwrap_or(BreakKind::Same)
    }

    fn arrange_multiline_string_quotes(
        &mut self,
        opening_quote: TokenSyntax<'a>,
        segments: impl SyntaxCollection<'a>,
        closing_quote: TokenSyntax<'a>,
        break_kind: BreakKind,
    ) {
        self.after(
            opening_quote,
            &[Token::Break {
                kind: break_kind,
                size: 0,
                newlines: NewlineBehavior::HARD,
            }],
        );
        if !segments.is_empty() {
            self.before(
                closing_quote,
                &[Token::break_newlines(break_kind, NewlineBehavior::HARD)],
            );
        }
    }

    pub fn visit_string_segment(&mut self, node: StringSegmentSyntax<'a>) -> VisitorContinueKind {
        let string_literal_parent = enclosing_string(*node);
        let break_kind = string_literal_parent.map_or(BreakKind::Same, |parent| {
            self.multiline_string_break_kind(parent)
        });
        let is_multiline_string = string_literal_parent
            .is_some_and(|parent| is_multiline(parent) && parent.opening_pounds().is_none());
        let reflow = self.config.reflow_multiline_string_literals;
        let reflows = is_multiline_string && reflow != MultilineStringReflowBehavior::Never;

        let segment_text = node.content().text();
        let line = segment_text
            .strip_suffix('\n')
            .filter(|line| !line.ends_with('\r'));
        if let Some(remainder) = line {
            if !remainder.is_empty() {
                self.emit_segment_text_tokens(break_kind, remainder, reflows);
            }
            self.append_token(Token::break_newlines(break_kind, NewlineBehavior::HARD));
        } else {
            self.emit_segment_text_tokens(break_kind, segment_text, reflows);
        }

        if reflow != MultilineStringReflowBehavior::Always
            && let Some(continuation) = multiline_string_continuation(node.trailing_trivia())
        {
            if self.tokens.last().is_some_and(is_escaped_break) {
                self.tokens.pop();
            }
            self.append_token(Token::Syntax(node.arena().str(&continuation)));
            self.append_token(Token::break_newlines(break_kind, NewlineBehavior::HARD));
        }
        VisitorContinueKind::SkipChildren
    }

    fn emit_segment_text_tokens(&mut self, break_kind: BreakKind, segment: &'a str, reflows: bool) {
        if reflows {
            self.emit_multiline_segment_text_tokens(break_kind, segment);
        } else {
            self.append_token(Token::Syntax(segment));
        }
    }

    fn emit_multiline_segment_text_tokens(&mut self, break_kind: BreakKind, segment: &'a str) {
        let mut rest = segment;
        while let Some(first) = rest.chars().next() {
            let is_whitespace = first.is_whitespace();
            let end = rest
                .find(|c: char| c.is_whitespace() != is_whitespace)
                .unwrap_or(rest.len());
            let (run, tail) = rest.split_at(end);
            self.append_token(Token::Syntax(run));
            if is_whitespace {
                self.append_token(Token::Break {
                    kind: break_kind,
                    size: 0,
                    newlines: NewlineBehavior::Escaped,
                });
            }
            rest = tail;
        }
    }
}

fn touches_a_comment(operator: ExprSyntax<'_>) -> bool {
    let is_comment = |pieces: &[TriviaPiece<'_>]| {
        pieces.iter().any(|piece| {
            matches!(
                piece,
                TriviaPiece::LineComment(_) | TriviaPiece::BlockComment(_)
            )
        })
    };
    let around = [
        operator
            .previous_token()
            .map(|token| token.trailing_trivia()),
        operator.first_token().map(|token| token.leading_trivia()),
        operator.last_token().map(|token| token.trailing_trivia()),
        operator.next_token().map(|token| token.leading_trivia()),
    ];
    around.into_iter().flatten().any(is_comment)
}

fn enclosing_string(segment: Syntax<'_>) -> Option<StringLiteralExprSyntax<'_>> {
    segment
        .parent()
        .and_then(|parent| parent.as_::<StringLiteralSegmentListSyntax<'_>>())
        .and_then(|list| list.parent())
        .and_then(|parent| parent.as_::<StringLiteralExprSyntax<'_>>())
}

fn enclosing_multiline_string(segment: Syntax<'_>) -> Option<StringLiteralExprSyntax<'_>> {
    enclosing_string(segment).filter(|literal| is_multiline(*literal))
}

fn is_multiline(literal: StringLiteralExprSyntax<'_>) -> bool {
    literal.opening_quote().token_kind() == TokenKind::MultilineStringQuote
}

fn called_member_of_reference(
    called_expression: ExprSyntax<'_>,
) -> Option<(ExprSyntax<'_>, TokenSyntax<'_>)> {
    let member_access = called_expression.as_::<MemberAccessExprSyntax<'_>>()?;
    let base = member_access.base()?;
    base.is::<DeclReferenceExprSyntax<'_>>()
        .then(|| (base, member_access.decl_name().base_name()))
}

fn follows_modifying_keyword(base: ExprSyntax<'_>) -> bool {
    base.previous_token()
        .and_then(|token| token.parent())
        .is_some_and(|parent| keyword_modified_expression(parent).is_some())
}

fn must_break_before_closing_delimiter(
    expression: Syntax<'_>,
    arguments: LabeledExprListSyntax<'_>,
) -> bool {
    expression.parent().is_some_and(|parent| {
        matches!(
            parent.kind(),
            SyntaxKind::MemberAccessExpr | SyntaxKind::PostfixIfConfigExpr
        )
    }) && !is_compact_single_function_call_argument(arguments)
}

fn connecting_token_for_keyword_modified_expr(
    expression: ExprSyntax<'_>,
) -> Option<TokenSyntax<'_>> {
    if let Some(inner) =
        keyword_modified_expression(*expression).or_else(|| called_expression(expression))
    {
        return connecting_token_for_keyword_modified_expr(inner);
    }
    if let Some(member_access) = expression.as_::<MemberAccessExprSyntax<'_>>()
        && let Some(base) = member_access.base()
    {
        return if base.is::<DeclReferenceExprSyntax<'_>>() {
            Some(member_access.decl_name().base_name())
        } else {
            connecting_token_for_keyword_modified_expr(base)
        };
    }
    if expression.is::<DeclReferenceExprSyntax<'_>>() {
        return expression.last_token();
    }
    None
}
