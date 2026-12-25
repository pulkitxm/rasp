use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::with_children;
use crate::syntax::{
    ClosureExprSyntax, ConditionElementSyntax, ExprSyntax, FunctionCallExprSyntax, GuardStmtSyntax,
    IfExprSyntax, Kinds, RepeatStmtSyntax, SwitchExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
    SyntaxRewriter, TokenSyntax, TriviaPiece, TupleExprSyntax, WhileStmtSyntax,
};

pub struct NoParensAroundConditions<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoParensAroundConditions<'a> {
    const NAME: &'static str = "NoParensAroundConditions";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::IfExpr,
        SyntaxKind::ConditionElement,
        SyntaxKind::GuardStmt,
        SyntaxKind::SwitchExpr,
        SyntaxKind::RepeatStmt,
        SyntaxKind::WhileStmt,
    ]);
    const PROMISE: Promise = Promise::SameWordsBut(&["(", ")"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(node) = node.as_::<IfExprSyntax<'a>>() {
            return self.visit_if_expr(node);
        }
        if let Some(node) = node.as_::<ConditionElementSyntax<'a>>() {
            return self.visit_condition_element(node);
        }
        if let Some(node) = node.as_::<GuardStmtSyntax<'a>>() {
            return self.visit_guard_stmt(node);
        }
        if let Some(node) = node.as_::<SwitchExprSyntax<'a>>() {
            return self.visit_switch_expr(node);
        }
        if let Some(node) = node.as_::<RepeatStmtSyntax<'a>>() {
            return self.visit_repeat_stmt(node);
        }
        if let Some(node) = node.as_::<WhileStmtSyntax<'a>>() {
            return self.visit_while_stmt(node);
        }
        self.visit_children(node)
    }
}

impl<'a> NoParensAroundConditions<'a> {
    fn visit_if_expr(&mut self, node: IfExprSyntax<'a>) -> Syntax<'a> {
        let conditions = self.visit_node(*node.conditions());
        let body = self.visit_node(*node.body());
        let else_body = node.else_body().map(|else_body| self.visit(else_body));
        with_children(
            *node,
            &[
                (
                    IfExprSyntax::IF_KEYWORD,
                    Some(with_keyword_trailing_trivia(node.if_keyword())),
                ),
                (IfExprSyntax::CONDITIONS, Some(conditions)),
                (IfExprSyntax::BODY, Some(body)),
                (IfExprSyntax::ELSE_BODY, else_body),
            ],
        )
    }

    fn visit_condition_element(&mut self, node: ConditionElementSyntax<'a>) -> Syntax<'a> {
        let new_expr = node
            .condition()
            .as_::<ExprSyntax<'a>>()
            .and_then(|condition| self.minimal_single_expression(condition));
        match new_expr {
            Some(new_expr) => with_children(
                *node,
                &[(ConditionElementSyntax::CONDITION, Some(new_expr))],
            ),
            None => self.visit_children(*node),
        }
    }

    fn visit_guard_stmt(&mut self, node: GuardStmtSyntax<'a>) -> Syntax<'a> {
        let conditions = self.visit_node(*node.conditions());
        let body = self.visit_node(*node.body());
        with_children(
            *node,
            &[
                (
                    GuardStmtSyntax::GUARD_KEYWORD,
                    Some(with_keyword_trailing_trivia(node.guard_keyword())),
                ),
                (GuardStmtSyntax::CONDITIONS, Some(conditions)),
                (GuardStmtSyntax::BODY, Some(body)),
            ],
        )
    }

    fn visit_switch_expr(&mut self, node: SwitchExprSyntax<'a>) -> Syntax<'a> {
        let Some(new_subject) = self.minimal_single_expression(node.subject()) else {
            return self.visit_children(*node);
        };
        let cases = self.visit_node(*node.cases());
        with_children(
            *node,
            &[
                (
                    SwitchExprSyntax::SWITCH_KEYWORD,
                    Some(with_keyword_trailing_trivia(node.switch_keyword())),
                ),
                (SwitchExprSyntax::SUBJECT, Some(new_subject)),
                (SwitchExprSyntax::CASES, Some(cases)),
            ],
        )
    }

    fn visit_repeat_stmt(&mut self, node: RepeatStmtSyntax<'a>) -> Syntax<'a> {
        let Some(new_condition) = self.minimal_single_expression(node.condition()) else {
            return self.visit_children(*node);
        };
        let body = self.visit_node(*node.body());
        with_children(
            *node,
            &[
                (RepeatStmtSyntax::BODY, Some(body)),
                (
                    RepeatStmtSyntax::WHILE_KEYWORD,
                    Some(with_keyword_trailing_trivia(node.while_keyword())),
                ),
                (RepeatStmtSyntax::CONDITION, Some(new_condition)),
            ],
        )
    }

    fn visit_while_stmt(&mut self, node: WhileStmtSyntax<'a>) -> Syntax<'a> {
        let conditions = self.visit_node(*node.conditions());
        let body = self.visit_node(*node.body());
        with_children(
            *node,
            &[
                (
                    WhileStmtSyntax::WHILE_KEYWORD,
                    Some(with_keyword_trailing_trivia(node.while_keyword())),
                ),
                (WhileStmtSyntax::CONDITIONS, Some(conditions)),
                (WhileStmtSyntax::BODY, Some(body)),
            ],
        )
    }

    fn minimal_single_expression(&mut self, original: ExprSyntax<'a>) -> Option<Syntax<'a>> {
        let tuple = original.as_::<TupleExprSyntax<'a>>()?;
        let expr = tuple.elements().only()?.expression();
        if let Some(call) = expr.as_::<FunctionCallExprSyntax<'a>>()
            && (call.trailing_closure().is_some()
                || call.called_expression().is::<ClosureExprSyntax<'a>>())
        {
            return Some(*tuple);
        }
        Some(
            self.visit(*expr)
                .with_leading_trivia(tuple.left_paren().leading_trivia())
                .with_trailing_trivia(tuple.right_paren().trailing_trivia()),
        )
    }
}

fn with_keyword_trailing_trivia(keyword: TokenSyntax<'_>) -> Syntax<'_> {
    if keyword.trailing_trivia().is_empty() {
        keyword.with_trailing_trivia(&[TriviaPiece::Spaces(1)])
    } else {
        *keyword
    }
}

#[cfg(test)]
mod tests {
    use super::NoParensAroundConditions;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn parens_around_conditions() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        if (x) {}
        while (x) {}
        guard (x), (y), (x == 3) else {}
        if (foo { x }) {}
        repeat {} while(x)
        switch (4) { default: break }
        "#,
            r#"
        if x {}
        while x {}
        guard x, y, x == 3 else {}
        if (foo { x }) {}
        repeat {} while x
        switch 4 { default: break }
        "#,
        );
    }

    #[test]
    fn parens_around_nested_parenthesized_statements() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        switch (a) {
          case 1:
            switch (b) {
              default: break
            }
        }
        if (x) {
          if (y) {
          } else if (z) {
          } else {
          }
        } else if (w) {
        }
        "#,
            r#"
        switch a {
          case 1:
            switch b {
              default: break
            }
        }
        if x {
          if y {
          } else if z {
          } else {
          }
        } else if w {
        }
        "#,
        );
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        while (x) {
          while (y) {}
        }
        guard (x), (y), (x == 3) else {
          guard (a), (b), (c == x) else {
            return
          }
          return
        }
        repeat {
          repeat {
          } while (y)
        } while(x)
        if (foo.someCall({ if (x) {} })) {}
        "#,
            r#"
        while x {
          while y {}
        }
        guard x, y, x == 3 else {
          guard a, b, c == x else {
            return
          }
          return
        }
        repeat {
          repeat {
          } while y
        } while x
        if foo.someCall({ if x {} }) {}
        "#,
        );
    }

    #[test]
    fn parens_around_nested_unparenthesized_statements() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        switch b {
          case 2:
            switch (d) {
              default: break
            }
        }
        if x {
          if (y) {
          } else if (z) {
          } else {
          }
        } else if (w) {
        }
        while x {
          while (y) {}
        }
        repeat {
          repeat {
          } while (y)
        } while x
        if foo.someCall({ if (x) {} }) {}
        "#,
            r#"
        switch b {
          case 2:
            switch d {
              default: break
            }
        }
        if x {
          if y {
          } else if z {
          } else {
          }
        } else if w {
        }
        while x {
          while y {}
        }
        repeat {
          repeat {
          } while y
        } while x
        if foo.someCall({ if x {} }) {}
        "#,
        );
    }

    #[test]
    fn parens_around_if_and_switch_exprs() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        let x = if (x) {}
        let y = switch (4) { default: break }
        func foo() {
          return if (x) {}
        }
        func bar() {
          return switch (4) { default: break }
        }
        "#,
            r#"
        let x = if x {}
        let y = switch 4 { default: break }
        func foo() {
          return if x {}
        }
        func bar() {
          return switch 4 { default: break }
        }
        "#,
        );
    }

    #[test]
    fn parens_around_ambiguous_conditions() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        if ({ true }()) {}
        if (functionWithTrailingClosure { 5 }) {}
        "#,
            r#"
        if ({ true }()) {}
        if (functionWithTrailingClosure { 5 }) {}
        "#,
        );
    }

    #[test]
    fn keyword_always_has_trailing_space() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        if(x) {}
        while(x) {}
        guard(x),(y),(x == 3) else {}
        repeat {} while(x)
        switch(4) { default: break }
        "#,
            r#"
        if x {}
        while x {}
        guard x,y,x == 3 else {}
        repeat {} while x
        switch 4 { default: break }
        "#,
        );
    }

    #[test]
    fn block_comments_before_condition_are_preserved() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        if/*foo*/(x) {}
        while/*foo*/(x) {}
        guard/*foo*/(x), /*foo*/(y), /*foo*/(x == 3) else {}
        repeat {} while/*foo*/(x)
        switch/*foo*/(4) { default: break }
        "#,
            r#"
        if/*foo*/x {}
        while/*foo*/x {}
        guard/*foo*/x, /*foo*/y, /*foo*/x == 3 else {}
        repeat {} while/*foo*/x
        switch/*foo*/4 { default: break }
        "#,
        );
    }

    #[test]
    fn comments_after_keyword_are_preserved() {
        assert_formatting(
            NoParensAroundConditions::NAME,
            r#"
        if /*foo*/ // bar
          (x) {}
        while /*foo*/ // bar
          (x) {}
        guard /*foo*/ // bar
          (x), /*foo*/ // bar
          (y), /*foo*/ // bar
          (x == 3) else {}
        repeat {} while /*foo*/ // bar
          (x)
        switch /*foo*/ // bar
          (4) { default: break }
        "#,
            r#"
        if /*foo*/ // bar
          x {}
        while /*foo*/ // bar
          x {}
        guard /*foo*/ // bar
          x, /*foo*/ // bar
          y, /*foo*/ // bar
          x == 3 else {}
        repeat {} while /*foo*/ // bar
          x
        switch /*foo*/ // bar
          4 { default: break }
        "#,
        );
    }
}
