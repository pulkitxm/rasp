use super::TokenStreamCreator;
use crate::format::token::{BreakKind, Token};
use crate::syntax::*;

struct InsertedBreaks {
    has_compound_expression: bool,
    has_member_access: bool,
}

const CONTEXTUAL: Token<'static> = Token::brk(BreakKind::Contextual, 0);

pub fn called_expression(expression: ExprSyntax<'_>) -> Option<ExprSyntax<'_>> {
    if let Some(call) = expression.as_::<FunctionCallExprSyntax<'_>>() {
        return Some(call.called_expression());
    }
    let call = expression.as_::<SubscriptCallExprSyntax<'_>>()?;
    Some(call.called_expression())
}

pub fn is_nested_in_postfix_if_config(node: Syntax<'_>) -> bool {
    for this in node.ancestors_or_self() {
        let Some(parent) = this.parent() else {
            return false;
        };
        if this.is::<LabeledExprSyntax<'_>>() {
            return false;
        }
        if this.is::<IfConfigDeclSyntax<'_>>() && parent.is::<PostfixIfConfigExprSyntax<'_>>() {
            return true;
        }
    }
    false
}

impl<'a> TokenStreamCreator<'a> {
    pub fn clear_contextual_break_state(&mut self, expression: Syntax<'a>) {
        if self.root_exprs.remove(&expression.id()) {
            self.pre_visited_exprs.clear();
        }
    }

    pub fn pre_visit_inserting_contextual_breaks(&mut self, expression: ExprSyntax<'a>) {
        if !self.pre_visited_exprs.contains(&expression.id()) {
            self.root_exprs.insert(expression.id());
            self.insert_contextual_breaks(expression, true);
        }
    }

    fn insert_contextual_breaks(
        &mut self,
        expression: ExprSyntax<'a>,
        is_top_level: bool,
    ) -> InsertedBreaks {
        self.pre_visited_exprs.insert(expression.id());
        if let Some(member_access) = expression.as_::<MemberAccessExprSyntax<'a>>() {
            return self.insert_member_access_breaks(expression, member_access, is_top_level);
        }
        if let Some(postfix_if) = expression.as_::<PostfixIfConfigExprSyntax<'a>>()
            && let Some(base) = postfix_if.base()
        {
            return self.insert_postfix_if_breaks(expression, postfix_if.config(), base);
        }
        if let Some(called_expression) = called_expression(expression) {
            return self.insert_calling_breaks(expression, called_expression, is_top_level);
        }

        self.wrap_in_breaking_context(expression);
        InsertedBreaks {
            has_compound_expression: !expression.is::<DeclReferenceExprSyntax<'a>>(),
            has_member_access: false,
        }
    }

    fn wrap_in_breaking_context(&mut self, expression: ExprSyntax<'a>) {
        self.before(expression.first_token(), &[Token::ContextualBreakingStart]);
        self.after(expression.last_token(), &[Token::ContextualBreakingEnd]);
    }

    fn insert_member_access_breaks(
        &mut self,
        expression: ExprSyntax<'a>,
        member_access: MemberAccessExprSyntax<'a>,
        is_top_level: bool,
    ) -> InsertedBreaks {
        let base = member_access.base();
        let is_called = expression.parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                SyntaxKind::FunctionCallExpr | SyntaxKind::SubscriptCallExpr
            )
        });
        if base.is_some() && !is_called {
            self.before(member_access.period(), &[CONTEXTUAL]);
        }
        let has_compound_expression = base.is_some_and(|base| {
            self.insert_contextual_breaks(base, false)
                .has_compound_expression
        });
        if is_top_level {
            self.wrap_in_breaking_context(expression);
        }
        InsertedBreaks {
            has_compound_expression,
            has_member_access: true,
        }
    }

    fn insert_postfix_if_breaks(
        &mut self,
        expression: ExprSyntax<'a>,
        config: IfConfigDeclSyntax<'a>,
        base: ExprSyntax<'a>,
    ) -> InsertedBreaks {
        self.wrap_in_breaking_context(expression);
        for clause in config.clauses().iter() {
            self.before(clause.pound_keyword(), &[CONTEXTUAL]);
        }
        self.before(config.pound_endif(), &[CONTEXTUAL]);
        self.after(config.pound_endif(), &[Token::brk(BreakKind::Same, 0)]);
        self.insert_contextual_breaks(base, false)
    }

    fn insert_calling_breaks(
        &mut self,
        expression: ExprSyntax<'a>,
        called_expression: ExprSyntax<'a>,
        is_top_level: bool,
    ) -> InsertedBreaks {
        let InsertedBreaks {
            has_compound_expression,
            has_member_access,
        } = self.insert_contextual_breaks(called_expression, false);

        let should_group = has_member_access
            && (has_compound_expression || !is_top_level)
            && self
                .config
                .line_break_around_multiline_expression_chain_components;
        let (before_tokens, after_tokens): (&[Token<'a>], &[Token<'a>]) = if should_group {
            (
                &[Token::ContextualBreakingStart, Token::OPEN],
                &[Token::ContextualBreakingEnd, Token::Close],
            )
        } else {
            (
                &[Token::ContextualBreakingStart],
                &[Token::ContextualBreakingEnd],
            )
        };

        if let Some(member_access) = called_expression.as_::<MemberAccessExprSyntax<'a>>() {
            let period = member_access.period();
            if member_access.base().is_some() {
                let kind = if is_nested_in_postfix_if_config(*member_access) {
                    BreakKind::Same
                } else {
                    BreakKind::Contextual
                };
                self.before(period, &[Token::brk(kind, 0)]);
            }
            self.before(period, before_tokens);
            self.after(expression.last_token(), after_tokens);
            if is_top_level {
                self.wrap_in_breaking_context(expression);
            }
        } else {
            self.before(expression.first_token(), before_tokens);
            self.after(expression.last_token(), after_tokens);
        }
        InsertedBreaks {
            has_compound_expression: true,
            has_member_access,
        }
    }
}
