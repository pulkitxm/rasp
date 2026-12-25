use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{with_layout, without_leading_spaces};
use crate::operators::{PrecedenceGroup, infix_precedence_group};
use crate::syntax::{
    AccessorDeclSyntax, AssignmentExprSyntax, BinaryOperatorExprSyntax, ClosureExprSyntax,
    CodeBlockItemSyntax, FunctionDeclSyntax, InfixOperatorExprSyntax, Keyword, Kinds,
    PatternBindingSyntax, Raw, ReturnClauseSyntax, ReturnStmtSyntax, SubscriptDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxRewriter, TriviaPiece, TupleTypeSyntax, TypeSyntax,
};

pub struct NoAssignmentInExpressions<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoAssignmentInExpressions<'a> {
    const NAME: &'static str = "NoAssignmentInExpressions";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::ReturnStmt]);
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
        let result = result_of(node);
        let mut new_items = Vec::with_capacity(node.raw().children().len());
        for item in node.children() {
            let visited_item = self.visit_children(item);
            match returned_assignment(visited_item, result) {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyResult {
    Nothing,
    Value,
    Unknown,
}

fn result_of(statements: Syntax<'_>) -> BodyResult {
    let of_clause = |clause: Option<ReturnClauseSyntax<'_>>| match clause {
        Some(clause) if !is_void(clause.type_()) => BodyResult::Value,
        _ => BodyResult::Nothing,
    };
    statements
        .ancestors()
        .find_map(|owner| match owner.kind() {
            SyntaxKind::FunctionDecl => {
                let function = owner.as_::<FunctionDeclSyntax<'_>>()?;
                Some(of_clause(function.signature().return_clause()))
            }
            SyntaxKind::ClosureExpr => {
                let signature = owner.as_::<ClosureExprSyntax<'_>>()?.signature();
                let clause = signature.and_then(|signature| signature.return_clause());
                Some(clause.map_or(BodyResult::Unknown, |clause| of_clause(Some(clause))))
            }
            SyntaxKind::AccessorDecl => {
                let accessor = owner.as_::<AccessorDeclSyntax<'_>>()?;
                let is_getter = accessor.accessor_specifier().is_keyword(Keyword::Get);
                (!is_getter).then_some(BodyResult::Nothing)
            }
            SyntaxKind::PatternBinding => {
                let annotation = owner.as_::<PatternBindingSyntax<'_>>()?.type_annotation()?;
                is_void(annotation.type_()).then_some(BodyResult::Nothing)
            }
            SyntaxKind::VariableDecl => Some(BodyResult::Value),
            SyntaxKind::SubscriptDecl => {
                let subscript = owner.as_::<SubscriptDeclSyntax<'_>>()?;
                Some(of_clause(Some(subscript.return_clause())))
            }
            SyntaxKind::InitializerDecl | SyntaxKind::DeinitializerDecl => {
                Some(BodyResult::Nothing)
            }
            _ => None,
        })
        .unwrap_or(BodyResult::Nothing)
}

fn is_void(type_: TypeSyntax<'_>) -> bool {
    if let Some(tuple) = type_.as_::<TupleTypeSyntax<'_>>() {
        let elements = tuple.elements();
        return elements.is_empty()
            || elements
                .only()
                .is_some_and(|element| is_void(element.type_()));
    }
    matches!(type_.trimmed_description().as_str(), "Void" | "Swift.Void")
}

fn has_optional_chain(node: Syntax<'_>) -> bool {
    node.kind() == SyntaxKind::OptionalChainingExpr || node.children().any(has_optional_chain)
}

fn returned_assignment(
    item: Syntax<'_>,
    result: BodyResult,
) -> Option<(ReturnStmtSyntax<'_>, InfixOperatorExprSyntax<'_>)> {
    let return_stmt = item
        .as_::<CodeBlockItemSyntax<'_>>()?
        .item()
        .as_::<ReturnStmtSyntax<'_>>()?;
    let assignment = return_stmt
        .expression()?
        .as_::<InfixOperatorExprSyntax<'_>>()
        .filter(|expr| match result {
            BodyResult::Nothing => is_assignment_expression(*expr),
            BodyResult::Unknown => {
                expr.operator().is::<AssignmentExprSyntax<'_>>()
                    && !has_optional_chain(*expr.left_operand())
            }
            BodyResult::Value => false,
        })?;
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
