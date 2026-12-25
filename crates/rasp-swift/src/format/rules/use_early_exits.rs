use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockItemSyntax, CodeBlockSyntax, ExpressionStmtSyntax,
    IfExprSyntax, Keyword, Kinds, Raw, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode,
    SyntaxRewriter, TriviaPiece,
};

#[derive(Debug)]
pub struct UseEarlyExits<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseEarlyExits<'a> {
    const NAME: &'static str = "UseEarlyExits";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::IfExpr]);
    const PROMISE: Promise = Promise::MovedWords(&["if", "guard", "else", "{", "}"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(items) = node.as_::<CodeBlockItemListSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let mut new_items: Vec<Option<Raw<'a>>> = Vec::new();
        for item in items.iter() {
            let Some((if_expr, else_body)) = if_with_early_exit(item) else {
                new_items.push(Some(self.visit_children(item.syntax()).raw()));
                continue;
            };
            let true_block = self.visit_children(if_expr.body().syntax());
            let Some(true_block) = true_block.as_::<CodeBlockSyntax<'a>>() else {
                new_items.push(Some(item.raw()));
                continue;
            };
            new_items.push(Some(self.make_guard_item(if_expr, else_body)));
            new_items.extend_from_slice(true_block.statements().raw().children());
        }
        let arena = self.context.arena;
        arena.root(arena.raw_layout(SyntaxKind::CodeBlockItemList, &new_items))
    }
}

impl<'a> UseEarlyExits<'a> {
    fn make_guard_item(
        &mut self,
        if_expr: IfExprSyntax<'a>,
        else_body: CodeBlockSyntax<'a>,
    ) -> Raw<'a> {
        let arena = self.context.arena;
        let guard_keyword = arena.keyword(
            Keyword::Guard,
            if_expr.if_keyword().leading_trivia(),
            &[TriviaPiece::Spaces(1)],
        );
        let else_keyword = arena.keyword(Keyword::Else, &[], &[TriviaPiece::Spaces(1)]);
        let body = self.visit_children(else_body.syntax());
        let guard_stmt = arena.raw_layout(
            SyntaxKind::GuardStmt,
            &[
                Some(guard_keyword.raw()),
                Some(if_expr.conditions().raw()),
                Some(else_keyword.raw()),
                Some(body.raw()),
            ],
        );
        arena.raw_layout(SyntaxKind::CodeBlockItem, &[Some(guard_stmt), None])
    }
}

fn if_with_early_exit(
    item: CodeBlockItemSyntax<'_>,
) -> Option<(IfExprSyntax<'_>, CodeBlockSyntax<'_>)> {
    let if_expr = item
        .item()
        .as_::<ExpressionStmtSyntax<'_>>()?
        .expression()
        .as_::<IfExprSyntax<'_>>()?;
    let else_body = if_expr.else_body()?.as_::<CodeBlockSyntax<'_>>()?;
    code_block_ends_with_early_exit(else_body).then_some((if_expr, else_body))
}

fn code_block_ends_with_early_exit(code_block: CodeBlockSyntax<'_>) -> bool {
    code_block.statements().last().is_some_and(|last| {
        matches!(
            last.item().kind(),
            SyntaxKind::ReturnStmt
                | SyntaxKind::ThrowStmt
                | SyntaxKind::BreakStmt
                | SyntaxKind::ContinueStmt
        )
    })
}

#[cfg(test)]
mod tests {
    use super::UseEarlyExits;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseEarlyExits::NAME;

    #[test]
    fn basic_if_else() {
        assert_exact_formatting(
            RULE,
            "if condition {
  trueBlock()
} else {
  falseBlock()
  return
}",
            "guard condition else {
  falseBlock()
  return
}
  trueBlock()",
        );
    }

    #[test]
    fn if_else_with_both_early_exiting() {
        assert_exact_formatting(
            RULE,
            "if condition {
  trueBlock()
  return
} else {
  falseBlock()
  return
}",
            "guard condition else {
  falseBlock()
  return
}
  trueBlock()
  return",
        );
    }

    #[test]
    fn else_ifs_do_not_change() {
        assert_exact_formatting(
            RULE,
            "if condition {
  trueBlock()
} else if otherCondition {
  otherBlock()
  return
}",
            "if condition {
  trueBlock()
} else if otherCondition {
  otherBlock()
  return
}",
        );
    }

    #[test]
    fn elses_at_end_of_else_ifs_do_not_change() {
        assert_exact_formatting(
            RULE,
            "if condition {
  trueBlock()
} else if otherCondition {
  otherBlock()
  return
} else {
  falseBlock()
  return
}",
            "if condition {
  trueBlock()
} else if otherCondition {
  otherBlock()
  return
} else {
  falseBlock()
  return
}",
        );
    }

    #[test]
    fn complex() {
        assert_exact_formatting(
            RULE,
            r#"func discombobulate(_ values: [Int]) throws -> Int {

  // Comment 1

  /*Comment 2*/ if let first = values.first {
    // Comment 3

    /// Doc comment
    if first >= 0 {
      // Comment 4
      var result = 0
      for value in values {
        result += invertedCombobulatorFactor(of: value)
      }
      return result
    } else {
      print("Can't have negative energy")
      throw DiscombobulationError.negativeEnergy
    }
  } else {
    print("The array was empty")
    throw DiscombobulationError.arrayWasEmpty
  }
}"#,
            r#"func discombobulate(_ values: [Int]) throws -> Int {

  // Comment 1

  /*Comment 2*/ guard let first = values.first else {
    print("The array was empty")
    throw DiscombobulationError.arrayWasEmpty
  }
    // Comment 3

    /// Doc comment
    guard first >= 0 else {
      print("Can't have negative energy")
      throw DiscombobulationError.negativeEnergy
    }
      // Comment 4
      var result = 0
      for value in values {
        result += invertedCombobulatorFactor(of: value)
      }
      return result
}"#,
        );
    }
}
