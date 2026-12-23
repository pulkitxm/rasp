use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::contains_spaces;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockSyntax, ConditionElementListSyntax, ContinueStmtSyntax,
    ExprSyntax, ExpressionStmtSyntax, ForStmtSyntax, GuardStmtSyntax, IfExprSyntax, Keyword, Kinds,
    Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter, TriviaPiece,
};

#[derive(Debug)]
pub struct UseWhereClausesInForLoops<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseWhereClausesInForLoops<'a> {
    const NAME: &'static str = "UseWhereClausesInForLoops";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::ForStmt]);
    const PROMISE: Promise =
        Promise::SameWordsBut(&["if", "guard", "else", "where", "{", "}", "continue"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(for_stmt) = node.as_::<ForStmtSyntax<'a>>() else {
            return self.visit_children(node);
        };
        if for_stmt.where_clause().is_some() {
            return node;
        }
        update_for_in_statement(for_stmt).unwrap_or(node)
    }
}

fn update_for_in_statement(for_stmt: ForStmtSyntax<'_>) -> Option<Syntax<'_>> {
    let statements = for_stmt.body().statements();
    let first_stmt = statements.first()?.item();
    if let Some(expression_stmt) = first_stmt.as_::<ExpressionStmtSyntax<'_>>() {
        let if_expr = expression_stmt.expression().as_::<IfExprSyntax<'_>>()?;
        if if_expr.else_keyword().is_some() || statements.len() != 1 {
            return None;
        }
        let condition = only_expression(if_expr.conditions())?;
        return Some(update_with_where_condition(
            for_stmt,
            condition,
            if_expr.body().statements(),
        ));
    }
    let guard_stmt = first_stmt.as_::<GuardStmtSyntax<'_>>()?;
    let body_item = guard_stmt.body().statements().only()?.item();
    if !body_item.is::<ContinueStmtSyntax<'_>>() {
        return None;
    }
    let condition = only_expression(guard_stmt.conditions())?;
    let remaining: Vec<_> = statements.iter().skip(1).collect();
    Some(update_with_where_condition(
        for_stmt,
        condition,
        statements.with_elements(&remaining),
    ))
}

fn only_expression(conditions: ConditionElementListSyntax<'_>) -> Option<ExprSyntax<'_>> {
    conditions.only()?.condition().as_()
}

fn update_with_where_condition<'a>(
    node: ForStmtSyntax<'a>,
    condition: ExprSyntax<'a>,
    statements: CodeBlockItemListSyntax<'a>,
) -> Syntax<'a> {
    let arena = node.arena();
    let where_leading_trivia: &[TriviaPiece<'a>] =
        if contains_spaces(node.sequence().trailing_trivia()) {
            &[]
        } else {
            &[TriviaPiece::Spaces(1)]
        };
    let where_keyword = arena.keyword(
        Keyword::Where,
        where_leading_trivia,
        &[TriviaPiece::Spaces(1)],
    );
    let where_clause = arena.root(arena.raw_layout(
        SyntaxKind::WhereClause,
        &[Some(where_keyword.raw()), Some(condition.raw())],
    ));
    let body = node
        .body()
        .with(CodeBlockSyntax::STATEMENTS, Some(statements.syntax()));
    node.with(ForStmtSyntax::WHERE_CLAUSE, Some(where_clause))
        .with(ForStmtSyntax::BODY, Some(body))
}

#[cfg(test)]
mod tests {
    use super::UseWhereClausesInForLoops;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseWhereClausesInForLoops::NAME;

    #[test]
    fn for_loop_where_clauses() {
        assert_exact_formatting(
            RULE,
            "for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  } else {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  } else if i > 40 {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  }
  print(i)
}

for i in [0, 1, 2, 3] {
  if let x = (2 as Int?) {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  guard i > 30 else {
    continue
  }
  print(i)
}",
            "for i in [0, 1, 2, 3] where i > 30 {
    print(i)
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  } else {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  } else if i > 40 {
    print(i)
  }
}

for i in [0, 1, 2, 3] {
  if i > 30 {
    print(i)
  }
  print(i)
}

for i in [0, 1, 2, 3] {
  if let x = (2 as Int?) {
    print(i)
  }
}

for i in [0, 1, 2, 3] where i > 30 {
  print(i)
}",
        );
    }
}
