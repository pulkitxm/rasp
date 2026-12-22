use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{with_layout, without_leading_spaces};
use crate::operators::{PrecedenceGroup, infix_precedence_group};
use crate::syntax::{
    AssignmentExprSyntax, BinaryOperatorExprSyntax, CodeBlockItemSyntax, InfixOperatorExprSyntax,
    Raw, ReturnStmtSyntax, Syntax, SyntaxKind, SyntaxRewriter, TriviaPiece,
};

pub struct NoAssignmentInExpressions<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoAssignmentInExpressions<'a> {
    const NAME: &'static str = "NoAssignmentInExpressions";
    const PROMISE: Promise = Promise::SameWordsBut(&["return"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::InfixOperatorExpr => node,
            SyntaxKind::CodeBlockItemList => self.visit_code_block_item_list(node),
            _ => self.visit_children(node),
        }
    }
}

impl<'a> NoAssignmentInExpressions<'a> {
    fn visit_code_block_item_list(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let mut new_items = Vec::with_capacity(node.raw().children().len());
        for item in node.children() {
            let visited_item = self.visit_children(item);
            match returned_assignment(visited_item) {
                Some((return_stmt, assignment)) => {
                    new_items.push(Some(self.assignment_item(return_stmt, assignment)));
                    new_items.push(Some(self.return_item(return_stmt)));
                }
                None => new_items.push(Some(visited_item.raw())),
            }
        }
        with_layout(node, &new_items)
    }

    fn assignment_item(
        &self,
        return_stmt: ReturnStmtSyntax<'a>,
        assignment: InfixOperatorExprSyntax<'a>,
    ) -> Raw<'a> {
        let keyword_trivia = return_stmt.return_keyword().trailing_trivia();
        let leading_trivia = [
            return_stmt.leading_trivia(),
            without_leading_spaces(keyword_trivia),
            assignment.leading_trivia(),
        ]
        .concat();
        self.code_block_item(*assignment, &leading_trivia, &[])
    }

    fn return_item(&self, return_stmt: ReturnStmtSyntax<'a>) -> Raw<'a> {
        self.code_block_item(
            return_stmt.with(ReturnStmtSyntax::EXPRESSION, None),
            &[TriviaPiece::Newlines(1)],
            return_stmt.trailing_trivia(),
        )
    }

    fn code_block_item(
        &self,
        item: Syntax<'a>,
        leading_trivia: &[TriviaPiece<'a>],
        trailing_trivia: &[TriviaPiece<'a>],
    ) -> Raw<'a> {
        let item = item
            .with_leading_trivia(leading_trivia)
            .with_trailing_trivia(trailing_trivia);
        self.context
            .arena
            .raw_layout(SyntaxKind::CodeBlockItem, &[Some(item.raw()), None])
    }
}

fn returned_assignment(
    item: Syntax<'_>,
) -> Option<(ReturnStmtSyntax<'_>, InfixOperatorExprSyntax<'_>)> {
    let return_stmt = item
        .as_::<CodeBlockItemSyntax<'_>>()?
        .item()
        .as_::<ReturnStmtSyntax<'_>>()?;
    let assignment = return_stmt
        .expression()?
        .as_::<InfixOperatorExprSyntax<'_>>()
        .filter(|expr| is_assignment_expression(*expr))?;
    Some((return_stmt, assignment))
}

fn is_assignment_expression(expr: InfixOperatorExprSyntax<'_>) -> bool {
    let operator = expr.operator();
    operator.is::<AssignmentExprSyntax<'_>>()
        || operator
            .as_::<BinaryOperatorExprSyntax<'_>>()
            .and_then(|binary| infix_precedence_group(binary.operator().text()))
            == Some(PrecedenceGroup::Assignment)
}

#[cfg(test)]
mod tests {
    use super::NoAssignmentInExpressions;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn assignment_in_expression_context_is_diagnosed() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        foo(bar, baz = quux, a + b)
        "#,
            r#"
        foo(bar, baz = quux, a + b)
        "#,
        );
    }

    #[test]
    fn return_statement_without_expression_is_unchanged() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return
        }
        "#,
            r#"
        func foo() {
          return
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_non_assignment_expression_is_unchanged() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return a + b
        }
        "#,
            r#"
        func foo() {
          return a + b
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_simple_assignment_expression_is_expanded() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return a = b
        }
        "#,
            r#"
        func foo() {
          a = b
        return
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_compound_assignment_expression_is_expanded() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return a += b
        }
        "#,
            r#"
        func foo() {
          a += b
        return
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_assignment_deals_with_leading_line_comment_sensibly() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          // some comment
          return a = b
        }
        "#,
            r#"
        func foo() {
          // some comment
          a = b
        return
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_assignment_deals_with_trailing_line_comment_sensibly() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return a = b  // some comment
        }
        "#,
            r#"
        func foo() {
          a = b
        return  // some comment
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_assignment_deals_with_trailing_block_comment_sensibly() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return a = b  /* some comment */
        }
        "#,
            r#"
        func foo() {
          a = b
        return  /* some comment */
        }
        "#,
        );
    }

    #[test]
    fn return_statement_with_assignment_deals_with_nested_block_comment_sensibly() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          return /* some comment */ a = b
        }
        "#,
            r#"
        func foo() {
          /* some comment */ a = b
        return
        }
        "#,
        );
    }

    #[test]
    fn try_and_await_and_unsafe_assignment_expressions_are_unchanged() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        func foo() {
          try a.b = c
          await a.b = c
          unsafe a.b = c
        }
        "#,
            r#"
        func foo() {
          try a.b = c
          await a.b = c
          unsafe a.b = c
        }
        "#,
        );
    }

    #[test]
    fn assignment_expressions_in_allowed_functions() {
        assert_formatting(
            NoAssignmentInExpressions::NAME,
            r#"
        // These should not diagnose.
        XCTAssertNoThrow(a = try b())
        XCTAssertNoThrow { a = try b() }
        XCTAssertNoThrow({ a = try b() })
        someRegularFunction({ a = b })
        someRegularFunction { a = b }

        // This should be diagnosed.
        someRegularFunction(a = b)
        "#,
            r#"
        // These should not diagnose.
        XCTAssertNoThrow(a = try b())
        XCTAssertNoThrow { a = try b() }
        XCTAssertNoThrow({ a = try b() })
        someRegularFunction({ a = b })
        someRegularFunction { a = b }

        // This should be diagnosed.
        someRegularFunction(a = b)
        "#,
        );
    }
}
