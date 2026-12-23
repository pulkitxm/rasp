use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::joined;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, ClosureExprSyntax,
    CodeBlockItemListSyntax, CodeBlockSyntax, FunctionDeclSyntax, Keyword, Kinds,
    PatternBindingSyntax, ReturnStmtSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxNode, SyntaxRewriter,
};

#[derive(Debug)]
pub struct OmitExplicitReturns<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for OmitExplicitReturns<'a> {
    const NAME: &'static str = "OmitExplicitReturns";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::FunctionDecl,
        SyntaxKind::SubscriptDecl,
        SyntaxKind::PatternBinding,
        SyntaxKind::ClosureExpr,
    ]);
    const PROMISE: Promise = Promise::SameWordsBut(&["return"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::FunctionDecl => self.visit_function_decl(node),
            SyntaxKind::SubscriptDecl => self.visit_subscript_decl(node),
            SyntaxKind::PatternBinding => self.visit_pattern_binding(node),
            SyntaxKind::ClosureExpr => self.visit_closure_expr(node),
            _ => self.visit_children(node),
        }
    }
}

impl<'a> OmitExplicitReturns<'a> {
    fn visit_function_decl(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let decl = self.visit_children(node);
        let body = decl
            .as_::<FunctionDeclSyntax<'a>>()
            .and_then(FunctionDeclSyntax::body);
        match body.and_then(omitting_return_in_body) {
            Some(body) => decl.with(FunctionDeclSyntax::BODY, Some(body)),
            None => decl,
        }
    }

    fn visit_subscript_decl(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let decl = self.visit_children(node);
        let accessor_block = decl
            .as_::<SubscriptDeclSyntax<'a>>()
            .and_then(SubscriptDeclSyntax::accessor_block);
        match accessor_block.and_then(transform_accessor_block) {
            Some(block) => decl.with(SubscriptDeclSyntax::ACCESSOR_BLOCK, Some(block)),
            None => decl,
        }
    }

    fn visit_pattern_binding(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let accessor_block = node
            .as_::<PatternBindingSyntax<'a>>()
            .and_then(PatternBindingSyntax::accessor_block);
        match accessor_block.and_then(transform_accessor_block) {
            Some(block) => node.with(PatternBindingSyntax::ACCESSOR_BLOCK, Some(block)),
            None => self.visit_children(node),
        }
    }

    fn visit_closure_expr(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let expr = self.visit_children(node);
        let return_stmt = expr
            .as_::<ClosureExprSyntax<'a>>()
            .and_then(|closure| contains_single_return(closure.statements()));
        match return_stmt.and_then(rewrap_returned_expression) {
            Some(statements) => expr.with(ClosureExprSyntax::STATEMENTS, Some(statements)),
            None => expr,
        }
    }
}

fn transform_accessor_block(accessor_block: AccessorBlockSyntax<'_>) -> Option<Syntax<'_>> {
    let accessors = accessor_block.accessors();
    let transformed = if let Some(list) = accessors.as_::<AccessorDeclListSyntax<'_>>() {
        let (index, getter) = list
            .iter()
            .enumerate()
            .find(|(_, accessor)| accessor.accessor_specifier().is_keyword(Keyword::Get))?;
        let body = omitting_return_in_body(getter.body()?)?;
        list.with(
            index,
            Some(getter.with(AccessorDeclSyntax::BODY, Some(body))),
        )
    } else {
        let getter = accessors.as_::<CodeBlockItemListSyntax<'_>>()?;
        rewrap_returned_expression(contains_single_return(getter)?)?
    };
    Some(accessor_block.with(AccessorBlockSyntax::ACCESSORS, Some(transformed)))
}

fn omitting_return_in_body(body: CodeBlockSyntax<'_>) -> Option<Syntax<'_>> {
    let statements = rewrap_returned_expression(contains_single_return(body.statements())?)?;
    Some(body.with(CodeBlockSyntax::STATEMENTS, Some(statements)))
}

fn contains_single_return(body: CodeBlockItemListSyntax<'_>) -> Option<ReturnStmtSyntax<'_>> {
    body.only()?.item().as_()
}

fn rewrap_returned_expression(return_stmt: ReturnStmtSyntax<'_>) -> Option<Syntax<'_>> {
    let arena = return_stmt.arena();
    let expression = return_stmt.expression()?.syntax();
    let leading = joined(
        arena,
        return_stmt.leading_trivia(),
        expression.leading_trivia(),
    );
    let expression = expression.with_leading_trivia(leading);
    let item = arena.raw_layout(SyntaxKind::CodeBlockItem, &[Some(expression.raw()), None]);
    Some(arena.root(arena.raw_layout(SyntaxKind::CodeBlockItemList, &[Some(item)])))
}

#[cfg(test)]
mod tests {
    use super::OmitExplicitReturns;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = OmitExplicitReturns::NAME;

    #[test]
    fn omit_return_in_function() {
        assert_exact_formatting(
            RULE,
            "  func test() -> Bool {
    return false
  }",
            "  func test() -> Bool {
    false
  }",
        );
    }

    #[test]
    fn omit_return_in_closure() {
        assert_exact_formatting(
            RULE,
            "  vals.filter {
    return $0.count == 1
  }",
            "  vals.filter {
    $0.count == 1
  }",
        );
    }

    #[test]
    fn omit_return_in_subscript() {
        assert_exact_formatting(
            RULE,
            "  struct Test {
    subscript(x: Int) -> Bool {
      return false
    }
  }

  struct Test {
    subscript(x: Int) -> Bool {
      get {
        return false
      }
      set { }
    }
  }",
            "  struct Test {
    subscript(x: Int) -> Bool {
      false
    }
  }

  struct Test {
    subscript(x: Int) -> Bool {
      get {
        false
      }
      set { }
    }
  }",
        );
    }

    #[test]
    fn omit_return_in_computed_vars() {
        assert_exact_formatting(
            RULE,
            "  var x: Int {
    return 42
  }

  struct Test {
    var x: Int {
      get {
        return 42
      }
      set { }
    }
  }",
            "  var x: Int {
    42
  }

  struct Test {
    var x: Int {
      get {
        42
      }
      set { }
    }
  }",
        );
    }

    #[test]
    fn in_variable_bindings() {
        assert_exact_formatting(
            RULE,
            "  var f = l.filter { return $0.a != o }
  var bar = l.filter {
    return $0.a != o
  }",
            "  var f = l.filter { $0.a != o }
  var bar = l.filter {
    $0.a != o
  }",
        );
    }

    #[test]
    fn in_variable_binding_with_trailing_trivia() {
        assert_exact_formatting(
            RULE,
            "  var f = l.filter {
    return $0.a != o // comment
  }",
            "  var f = l.filter {
    $0.a != o // comment
  }",
        );
    }
}
