use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::syntax::{
    ClosureParameterClauseSyntax, ClosureSignatureSyntax, FunctionTypeSyntax, Kinds,
    ReturnClauseSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter,
    TokenKind, Trivia, TriviaPiece, TupleTypeSyntax,
};

#[derive(Debug)]
pub struct ReturnVoidInsteadOfEmptyTuple<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for ReturnVoidInsteadOfEmptyTuple<'a> {
    const NAME: &'static str = "ReturnVoidInsteadOfEmptyTuple";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::FunctionType, SyntaxKind::ClosureSignature]);
    const PROMISE: Promise = Promise::SameWordsBut(&["(", ")", "Void"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(function_type) = node.as_::<FunctionTypeSyntax<'a>>() {
            return self.visit_function_type(function_type);
        }
        if let Some(signature) = node.as_::<ClosureSignatureSyntax<'a>>() {
            return self.visit_closure_signature(signature);
        }
        self.visit_children(node)
    }
}

impl<'a> ReturnVoidInsteadOfEmptyTuple<'a> {
    fn visit_function_type(&mut self, node: FunctionTypeSyntax<'a>) -> Syntax<'a> {
        let Some(return_clause) = returning_void(node.return_clause()) else {
            return self.visit_children(node.syntax());
        };
        let parameters = self.visit_children(node.parameters().syntax());
        node.with(FunctionTypeSyntax::PARAMETERS, Some(parameters))
            .with(FunctionTypeSyntax::RETURN_CLAUSE, Some(return_clause))
    }

    fn visit_closure_signature(&mut self, node: ClosureSignatureSyntax<'a>) -> Syntax<'a> {
        let Some(return_clause) = node.return_clause().and_then(returning_void) else {
            return self.visit_children(node.syntax());
        };
        let parameter_clause = node.parameter_clause().map(|parameter_clause| {
            if parameter_clause.is::<ClosureParameterClauseSyntax<'a>>() {
                self.visit_children(parameter_clause)
            } else {
                parameter_clause
            }
        });
        node.with(ClosureSignatureSyntax::PARAMETER_CLAUSE, parameter_clause)
            .with(ClosureSignatureSyntax::RETURN_CLAUSE, Some(return_clause))
    }
}

fn returning_void(return_clause: ReturnClauseSyntax<'_>) -> Option<Syntax<'_>> {
    let return_type = return_clause
        .type_()
        .as_::<TupleTypeSyntax<'_>>()
        .filter(|return_type| return_type.elements().is_empty())?;
    if has_non_whitespace_trivia(return_type.left_paren().trailing_trivia())
        || has_non_whitespace_trivia(return_type.right_paren().leading_trivia())
    {
        return None;
    }
    let void_type = make_void_identifier_type(return_type);
    Some(return_clause.with(ReturnClauseSyntax::TYPE, Some(void_type)))
}

fn has_non_whitespace_trivia(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| piece.is_comment() || matches!(piece, TriviaPiece::UnexpectedText(_)))
}

fn make_void_identifier_type(node: TupleTypeSyntax<'_>) -> Syntax<'_> {
    let arena = node.arena();
    let name = arena.token(
        TokenKind::Identifier,
        "Void",
        node.leading_trivia(),
        node.trailing_trivia(),
    );
    arena.root(arena.raw_layout(SyntaxKind::IdentifierType, &[None, Some(name.raw()), None]))
}

#[cfg(test)]
mod tests {
    use super::ReturnVoidInsteadOfEmptyTuple;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = ReturnVoidInsteadOfEmptyTuple::NAME;

    #[test]
    fn basic() {
        assert_exact_formatting(
            RULE,
            "let callback: () -> ()
typealias x = (Int) -> ()
func y() -> (Int) -> () { return }
func z(d: (Bool) -> ()) {}",
            "let callback: () -> Void
typealias x = (Int) -> Void
func y() -> (Int) -> Void { return }
func z(d: (Bool) -> Void) {}",
        );
    }

    #[test]
    fn nested_function_types() {
        assert_exact_formatting(
            RULE,
            "typealias Nested1 = (() -> ()) -> Int
typealias Nested2 = (() -> ()) -> ()
typealias Nested3 = (Int) -> (() -> ())",
            "typealias Nested1 = (() -> Void) -> Int
typealias Nested2 = (() -> Void) -> Void
typealias Nested3 = (Int) -> (() -> Void)",
        );
    }

    #[test]
    fn closure_signatures() {
        assert_exact_formatting(
            RULE,
            "callWithTrailingClosure(arg) { arg -> () in body }
callWithTrailingClosure(arg) { arg -> () in
  nestedCallWithTrailingClosure(arg) { arg -> () in
    body
  }
}
callWithTrailingClosure(arg) { (arg: () -> ()) -> Int in body }
callWithTrailingClosure(arg) { (arg: () -> ()) -> () in body }",
            "callWithTrailingClosure(arg) { arg -> Void in body }
callWithTrailingClosure(arg) { arg -> Void in
  nestedCallWithTrailingClosure(arg) { arg -> Void in
    body
  }
}
callWithTrailingClosure(arg) { (arg: () -> Void) -> Int in body }
callWithTrailingClosure(arg) { (arg: () -> Void) -> Void in body }",
        );
    }

    #[test]
    fn trivia_preservation() {
        assert_exact_formatting(
            RULE,
            "let callback: () -> /*foo*/()/*bar*/
let callback: ((Int) ->   /*foo*/   ()   /*bar*/) -> ()",
            "let callback: () -> /*foo*/Void/*bar*/
let callback: ((Int) ->   /*foo*/   Void   /*bar*/) -> Void",
        );
    }

    #[test]
    fn empty_tuple_with_internal_comments_is_diagnosed_but_not_replaced() {
        assert_exact_formatting(
            RULE,
            "let callback: () -> ( )
let callback: () -> (	)
let callback: () -> (
)
let callback: () -> ( /* please don't change me! */ )
let callback: () -> ( /** please don't change me! */ )
let callback: () -> (
  // don't change me either!
)
let callback: () -> (
  /// don't change me either!
)

let callback: (() -> ()) -> ( /* please don't change me! */ )
callWithTrailingClosure(arg) { (arg: () -> ()) -> ( /* no change */ ) in body }",
            "let callback: () -> Void
let callback: () -> Void
let callback: () -> Void
let callback: () -> ( /* please don't change me! */ )
let callback: () -> ( /** please don't change me! */ )
let callback: () -> (
  // don't change me either!
)
let callback: () -> (
  /// don't change me either!
)

let callback: (() -> Void) -> ( /* please don't change me! */ )
callWithTrailingClosure(arg) { (arg: () -> Void) -> ( /* no change */ ) in body }",
        );
    }

    #[test]
    fn empty_tuple_with_unexpected_text_is_not_replaced() {
        let source = "let callback: () -> (\u{feff})";
        assert_exact_formatting(RULE, source, source);
    }
}
