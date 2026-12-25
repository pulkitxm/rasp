use super::arrange::Braced;
use super::stacking::leftmost_multiline_string_literal;
use super::{LOOSE_CLOSE, TokenStreamCreator};
use crate::format::convenience::has_preceding_line_comment;
use crate::format::token::{BreakKind, NewlineBehavior, Token};
use crate::syntax::*;

impl<'a> TokenStreamCreator<'a> {
    pub fn visit_labeled_stmt(&mut self, node: LabeledStmtSyntax<'a>) {
        self.after(node.colon(), &[Token::SPACE]);
    }

    pub fn visit_if_expr(&mut self, node: IfExprSyntax<'a>) {
        let conditions = node.conditions();
        self.before(conditions.first_token(), &[Token::OPEN]);
        self.after(conditions.last_token(), &[Token::Close]);

        self.after(node.if_keyword(), &[Token::SPACE]);

        for condition in conditions.iter().skip(1) {
            self.arrange_continuation(*condition, 0);
        }

        self.arrange_body(node.body());

        let else_body = node.else_body();
        if let Some(else_keyword) = node.else_keyword() {
            self.arrange_else_keyword(else_keyword, else_body);
        }

        if let Some(body) = else_body.and_then(|body| body.as_::<CodeBlockSyntax<'a>>()) {
            self.arrange_body(body);
        }
    }

    fn arrange_else_keyword(
        &mut self,
        else_keyword: TokenSyntax<'a>,
        else_body: Option<Syntax<'a>>,
    ) {
        let preceding_break = if self.config.line_break_before_control_flow_keywords {
            Token::break_newlines(BreakKind::Same, NewlineBehavior::SOFT)
        } else if has_preceding_line_comment(*else_keyword) {
            Token::brk(BreakKind::Same, 1)
        } else {
            Token::SPACE
        };
        self.before(else_keyword, &[preceding_break]);

        let is_followed_by_line_comment = else_keyword
            .next_token()
            .is_some_and(|token| has_preceding_line_comment(*token));
        if is_followed_by_line_comment {
            self.after(else_keyword, &[Token::brk(BreakKind::Same, 1)]);
        } else if else_body.is_some_and(|body| body.is::<IfExprSyntax<'a>>()) {
            self.after(else_keyword, &[Token::SPACE]);
        }
    }

    pub fn visit_guard_stmt(&mut self, node: GuardStmtSyntax<'a>) {
        self.after(node.guard_keyword(), &[Token::SPACE]);

        for condition in node.conditions().iter() {
            self.arrange_continuation(*condition, 0);
        }

        let body = node.body();
        self.before(
            node.else_keyword(),
            &[Token::brk(BreakKind::Reset, 1), Token::OPEN],
        );
        self.after(node.else_keyword(), &[Token::SPACE]);
        self.before(body.left_brace(), &[Token::Close]);

        self.arrange_braces_and_contents(body, false, NewlineBehavior::ELECTIVE);
    }

    pub fn visit_for_stmt(&mut self, node: ForStmtSyntax<'a>) {
        self.arrange_for_modifiers(node);
        self.after(node.case_keyword(), &[Token::SPACE]);
        self.before(node.in_keyword(), &[Token::BREAK]);
        self.after(node.in_keyword(), &[Token::SPACE]);

        if let Some(type_annotation) = node.type_annotation() {
            self.arrange_type_annotation_continuation(type_annotation);
        }

        self.arrange_body(node.body());
    }

    fn arrange_for_modifiers(&mut self, node: ForStmtSyntax<'a>) {
        let modifiers: Vec<_> = [
            node.try_keyword(),
            node.await_keyword(),
            node.unsafe_keyword(),
        ]
        .into_iter()
        .flatten()
        .collect();
        match modifiers.as_slice() {
            [] => self.after(node.for_keyword(), &[Token::SPACE]),
            [only] => {
                self.after(node.for_keyword(), &[Token::BREAK]);
                self.after(*only, &[Token::BREAK]);
            }
            [first, middle @ .., last] => {
                self.after(node.for_keyword(), &[Token::BREAK]);
                self.before(*first, &[Token::OPEN]);
                for modifier in std::iter::once(first).chain(middle) {
                    self.after(*modifier, &[Token::BREAK]);
                }
                self.after(*last, &[Token::Close, Token::BREAK]);
            }
        }
    }

    pub fn visit_while_stmt(&mut self, node: WhileStmtSyntax<'a>) {
        self.after(node.while_keyword(), &[Token::SPACE]);
        for condition in node.conditions().iter().skip(1) {
            self.arrange_continuation(*condition, 0);
        }
        self.arrange_body(node.body());
    }

    pub fn visit_repeat_stmt(&mut self, node: RepeatStmtSyntax<'a>) {
        let body = node.body();
        self.arrange_body(body);

        if self.config.line_break_before_control_flow_keywords {
            self.before(
                node.while_keyword(),
                &[Token::brk(BreakKind::Same, 1), Token::OPEN],
            );
        } else {
            self.before(node.while_keyword(), &[Token::SPACE]);
            self.before(body.right_brace(), &[Token::OPEN]);
        }
        self.after(node.condition().last_token(), &[Token::Close]);
        self.after(node.while_keyword(), &[Token::SPACE]);
    }

    pub fn visit_do_stmt(&mut self, node: DoStmtSyntax<'a>) {
        if node.throws_clause().is_some() {
            self.after(node.do_keyword(), &[Token::brk(BreakKind::Same, 1)]);
        }
        self.arrange_body(node.body());
    }

    pub fn visit_catch_clause(&mut self, node: CatchClauseSyntax<'a>) {
        let catch_preceding_break = if self.config.line_break_before_control_flow_keywords {
            Token::break_newlines(BreakKind::Same, NewlineBehavior::SOFT)
        } else {
            Token::SPACE
        };
        self.before(node.catch_keyword(), &[catch_preceding_break]);

        let catch_items = node.catch_items();
        if catch_items.len() > 1 {
            for catch_item in catch_items.iter() {
                self.arrange_continuation(*catch_item, 1);
            }
        } else {
            self.before(catch_items.first_token(), &[Token::SPACE]);
        }

        self.arrange_body(node.body());
    }

    pub fn visit_defer_stmt(&mut self, node: DeferStmtSyntax<'a>) {
        self.arrange_body(node.body());
    }

    pub fn visit_break_stmt(&mut self, node: BreakStmtSyntax<'a>) {
        self.before(node.label(), &[Token::BREAK]);
    }

    pub fn visit_return_stmt(&mut self, node: ReturnStmtSyntax<'a>) {
        let Some(expression) = node.expression() else {
            return;
        };
        if leftmost_multiline_string_literal(expression).is_some() {
            self.before(expression.first_token(), &[Token::brk(BreakKind::OPEN, 1)]);
            self.after(expression.last_token(), &[Token::brk(LOOSE_CLOSE, 1)]);
        } else {
            self.before(expression.first_token(), &[Token::BREAK]);
        }
    }

    pub fn visit_throw_stmt(&mut self, node: ThrowStmtSyntax<'a>) {
        self.before(node.expression().first_token(), &[Token::BREAK]);
    }

    pub fn visit_continue_stmt(&mut self, node: ContinueStmtSyntax<'a>) {
        self.before(node.label(), &[Token::BREAK]);
    }

    pub fn visit_switch_expr(&mut self, node: SwitchExprSyntax<'a>) {
        let (left_brace, right_brace) = (node.left_brace(), node.right_brace());
        self.before(node.switch_keyword(), &[Token::OPEN]);
        self.after(node.switch_keyword(), &[Token::SPACE]);
        self.before(left_brace, &[Token::brk(BreakKind::Reset, 1)]);
        self.after(left_brace, &[Token::Close]);

        let cases = node.cases();
        for case in cases.iter() {
            if !case.is::<IfConfigDeclSyntax<'a>>() {
                continue;
            }
            if self.config.indent_switch_case_labels {
                self.before(case.first_token(), &[Token::brk(BreakKind::OPEN, 1)]);
                self.after(case.last_token(), &[Token::brk(BreakKind::CLOSE, 0)]);
            } else {
                self.before(case.first_token(), &[Token::brk(BreakKind::Same, 1)]);
            }
        }

        let newlines = if Braced::new(left_brace, cases, right_brace).is_completely_empty() {
            NewlineBehavior::ELECTIVE
        } else {
            NewlineBehavior::SOFT
        };
        self.before(
            right_brace,
            &[Token::Break {
                kind: BreakKind::Same,
                size: 0,
                newlines,
            }],
        );
    }

    pub fn visit_switch_case(&mut self, node: SwitchCaseSyntax<'a>) {
        let open_break = if self.config.indent_switch_case_labels {
            Token::brk(BreakKind::OPEN, 1)
        } else {
            Token::break_newlines(BreakKind::Same, NewlineBehavior::SOFT)
        };
        self.before(node.first_token(), &[open_break]);

        let last_attribute_token = node
            .attribute()
            .and_then(|attribute| attribute.last_token());
        self.after(last_attribute_token, &[Token::SPACE]);
        let last_label_token = node.label().last_token();
        self.after(
            last_label_token,
            &[
                Token::brk(BreakKind::Reset, 0),
                Token::brk(BreakKind::OPEN, 1),
                Token::OPEN,
            ],
        );

        let mut after_last_token_tokens = vec![Token::brk(BreakKind::CLOSE, 0), Token::Close];
        if self.config.indent_switch_case_labels {
            after_last_token_tokens.push(Token::brk(BreakKind::CLOSE, 0));
        }

        let last_token = node.last_token();
        if last_label_token == last_token {
            self.before(node.next_token(), &after_last_token_tokens);
        } else {
            self.after(last_token, &after_last_token_tokens);
        }
    }

    pub fn visit_switch_case_label(&mut self, node: SwitchCaseLabelSyntax<'a>) {
        self.before(node.case_keyword(), &[Token::OPEN]);
        self.after(node.case_keyword(), &[Token::SPACE]);

        let mut case_items = node.case_items().iter().peekable();
        while let Some(item) = case_items.next() {
            self.before(item.first_token(), &[Token::OPEN]);
            let Some(trailing_comma) = item.trailing_comma() else {
                self.after(item.last_token(), &[Token::Close]);
                continue;
            };
            let next_item_has_where_clause = case_items
                .peek()
                .is_some_and(|next| next.where_clause().is_some());
            let newlines = if item.where_clause().is_none() && next_item_has_where_clause {
                NewlineBehavior::SOFT
            } else {
                NewlineBehavior::ELECTIVE
            };
            self.after(
                trailing_comma,
                &[
                    Token::Close,
                    Token::break_newlines(BreakKind::Continue, newlines),
                ],
            );
        }

        self.after(node.colon(), &[Token::Close]);
        self.closing_delimiter_tokens.insert(node.colon().id());
    }

    pub fn visit_yield_stmt(&mut self, node: YieldStmtSyntax<'a>) {
        self.after(node.yield_keyword(), &[Token::SPACE]);
    }

    pub fn visit_discard_stmt(&mut self, node: DiscardStmtSyntax<'a>) {
        self.after(node.discard_keyword(), &[Token::SPACE]);
    }

    pub fn visit_condition_element(&mut self, node: ConditionElementSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.close_list_element(*node, node.trailing_comma());
        self.mark_closing_delimiter(node.trailing_comma());
    }

    pub fn visit_where_clause(&mut self, node: WhereClauseSyntax<'a>) {
        let is_in_catch_item = node
            .parent()
            .is_some_and(|parent| parent.is::<CatchItemSyntax<'a>>());
        let kind = if !self.config.line_break_before_control_flow_keywords && is_in_catch_item {
            BreakKind::Continue
        } else {
            BreakKind::Same
        };
        self.before(node.where_keyword(), &[Token::brk(kind, 1), Token::OPEN]);
        self.after(node.where_keyword(), &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_matching_pattern_condition(&mut self, node: MatchingPatternConditionSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.after(node.case_keyword(), &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_is_type_pattern(&mut self, node: IsTypePatternSyntax<'a>) {
        self.after(node.is_keyword(), &[Token::SPACE]);
    }

    pub fn visit_value_binding_pattern(&mut self, node: ValueBindingPatternSyntax<'a>) {
        self.after(node.binding_specifier(), &[Token::BREAK]);
    }

    pub fn visit_tuple_pattern(&mut self, node: TuplePatternSyntax<'a>) {
        self.arrange_inconsistent_delimiters(node.left_paren(), node.right_paren());
    }

    pub fn visit_tuple_pattern_element_list(&mut self, node: TuplePatternElementListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            TuplePatternElementSyntax::trailing_comma,
            |last| *last.pattern(),
            false,
        );
    }

    pub fn visit_tuple_pattern_element(&mut self, node: TuplePatternElementSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }
}
