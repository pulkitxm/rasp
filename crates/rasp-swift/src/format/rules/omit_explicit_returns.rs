use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::joined;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, AttributeListSyntax,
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
            _ => self.visit_children(node),
        }
    }
}

impl<'a> OmitExplicitReturns<'a> {
    fn visit_function_decl(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let decl = self.visit_children(node);
        if may_use_a_result_builder(node) {
            return decl;
        }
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
        if may_use_a_result_builder(node) {
            return decl;
        }
        let accessor_block = decl
            .as_::<SubscriptDeclSyntax<'a>>()
            .and_then(SubscriptDeclSyntax::accessor_block);
        match accessor_block.and_then(transform_accessor_block) {
            Some(block) => decl.with(SubscriptDeclSyntax::ACCESSOR_BLOCK, Some(block)),
            None => decl,
        }
    }

    fn visit_pattern_binding(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let owner = node
            .ancestors()
            .find(|ancestor| ancestor.kind() == SyntaxKind::VariableDecl);
        if owner.is_some_and(may_use_a_result_builder) {
            return self.visit_children(node);
        }
        let accessor_block = node
            .as_::<PatternBindingSyntax<'a>>()
            .and_then(PatternBindingSyntax::accessor_block);
        match accessor_block.and_then(transform_accessor_block) {
            Some(block) => node.with(PatternBindingSyntax::ACCESSOR_BLOCK, Some(block)),
            None => self.visit_children(node),
        }
    }
}

fn may_use_a_result_builder(declaration: Syntax<'_>) -> bool {
    let has_attributes = |node: Syntax<'_>| {
        node.children()
            .find_map(|child| child.as_::<AttributeListSyntax<'_>>())
            .is_some_and(|attributes| !attributes.is_empty())
    };
    let is_member = declaration
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem);
    let adopts_something = || {
        declaration
            .ancestors()
            .find(|ancestor| {
                matches!(
                    ancestor.kind(),
                    SyntaxKind::ActorDecl
                        | SyntaxKind::ClassDecl
                        | SyntaxKind::EnumDecl
                        | SyntaxKind::ExtensionDecl
                        | SyntaxKind::ProtocolDecl
                        | SyntaxKind::StructDecl
                )
            })
            .is_some_and(|owner| {
                owner
                    .children()
                    .any(|child| child.kind() == SyntaxKind::InheritanceClause)
            })
    };
    has_attributes(declaration) || is_member && adopts_something()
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
    fn keeps_return_where_a_result_builder_could_apply() {
        for source in [
            "  vals.filter {\n    return $0.count == 1\n  }",
            "  print(g { return 3 })",
            "  struct S {\n    @B var a: Int {\n      return 1\n    }\n  }",
            "  struct S: P {\n    var body: Int {\n      return 1\n    }\n\n    func text() -> Int {\n      return 1\n    }\n  }",
            "  extension S: P {\n    var body: Int {\n      return 1\n    }\n  }",
        ] {
            assert_exact_formatting(RULE, source, source);
        }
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
}
