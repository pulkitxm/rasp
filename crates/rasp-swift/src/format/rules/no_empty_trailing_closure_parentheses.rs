use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{has_any_comments, with_children};
use crate::syntax::{
    FunctionCallExprSyntax, Kinds, SubscriptCallExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
    SyntaxRewriter, TriviaPiece,
};

pub struct NoEmptyTrailingClosureParentheses<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoEmptyTrailingClosureParentheses<'a> {
    const NAME: &'static str = "NoEmptyTrailingClosureParentheses";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::FunctionCallExpr]);
    const PROMISE: Promise = Promise::SameWordsBut(&["(", ")"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let removable = node
            .as_::<FunctionCallExprSyntax<'a>>()
            .filter(|call| has_removable_parentheses(*call));
        let Some(call) = removable else {
            return self.visit_children(node);
        };
        let called_expression = self
            .visit(*call.called_expression())
            .with_trailing_trivia(&[TriviaPiece::Spaces(1)]);
        let trailing_closure = call.trailing_closure().map(|closure| self.visit(*closure));
        with_children(
            node,
            &[
                (
                    FunctionCallExprSyntax::CALLED_EXPRESSION,
                    Some(called_expression),
                ),
                (FunctionCallExprSyntax::LEFT_PAREN, None),
                (FunctionCallExprSyntax::RIGHT_PAREN, None),
                (FunctionCallExprSyntax::TRAILING_CLOSURE, trailing_closure),
            ],
        )
    }
}

fn has_removable_parentheses(call: FunctionCallExprSyntax<'_>) -> bool {
    let (Some(_), Some(left_paren), Some(right_paren)) = (
        call.trailing_closure(),
        call.left_paren(),
        call.right_paren(),
    ) else {
        return false;
    };
    let called_expression = call.called_expression();
    call.arguments().is_empty()
        && !has_any_comments(left_paren.trailing_trivia())
        && !has_any_comments(right_paren.leading_trivia())
        && called_expression.last_token().is_some()
        && !called_expression.is::<FunctionCallExprSyntax<'_>>()
        && !called_expression.is::<SubscriptCallExprSyntax<'_>>()
}

#[cfg(test)]
mod tests {
    use super::NoEmptyTrailingClosureParentheses;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn invalid_empty_paren_trailing_closure() {
        assert_formatting(
            NoEmptyTrailingClosureParentheses::NAME,
            r#"
        func greetEnthusiastically(_ nameProvider: () -> String) {
          // ...
        }
        func greetApathetically(_ nameProvider: () -> String) {
          // ...
        }
        greetEnthusiastically() { "John" }
        greetApathetically { "not John" }
        func myfunc(cls: MyClass) {
          cls.myClosure { $0 }
        }
        func myfunc(cls: MyClass) {
          cls.myBadClosure() { $0 }
        }
        DispatchQueue.main.async() {
          greetEnthusiastically() { "John" }
          DispatchQueue.main.async() {
            greetEnthusiastically() { "Willis" }
          }
        }
        DispatchQueue.global.async(inGroup: blah) {
          DispatchQueue.main.async() {
            greetEnthusiastically() { "Willis" }
          }
          DispatchQueue.main.async {
            greetEnthusiastically() { "Willis" }
          }
        }
        foo(bar() { baz }) { blah }
        "#,
            r#"
        func greetEnthusiastically(_ nameProvider: () -> String) {
          // ...
        }
        func greetApathetically(_ nameProvider: () -> String) {
          // ...
        }
        greetEnthusiastically { "John" }
        greetApathetically { "not John" }
        func myfunc(cls: MyClass) {
          cls.myClosure { $0 }
        }
        func myfunc(cls: MyClass) {
          cls.myBadClosure { $0 }
        }
        DispatchQueue.main.async {
          greetEnthusiastically { "John" }
          DispatchQueue.main.async {
            greetEnthusiastically { "Willis" }
          }
        }
        DispatchQueue.global.async(inGroup: blah) {
          DispatchQueue.main.async {
            greetEnthusiastically { "Willis" }
          }
          DispatchQueue.main.async {
            greetEnthusiastically { "Willis" }
          }
        }
        foo(bar { baz }) { blah }
        "#,
        );
    }

    #[test]
    fn do_not_remove_parens_containing_only_comments() {
        assert_formatting(
            NoEmptyTrailingClosureParentheses::NAME,
            r#"
        greetEnthusiastically(/*oldArg: x*/) { "John" }
        greetEnthusiastically(
          /*oldArg: x*/
        ) { "John" }
        greetEnthusiastically(
          // oldArg: x
        ) { "John" }
        "#,
            r#"
        greetEnthusiastically(/*oldArg: x*/) { "John" }
        greetEnthusiastically(
          /*oldArg: x*/
        ) { "John" }
        greetEnthusiastically(
          // oldArg: x
        ) { "John" }
        "#,
        );
    }

    #[test]
    fn do_not_remove_parens_in_curried_calls() {
        assert_formatting(
            NoEmptyTrailingClosureParentheses::NAME,
            r#"
        perform()() { foo }
        Executor.execute(executor)() { bar }
        withSubscript[baz]() { blah }
        "#,
            r#"
        perform()() { foo }
        Executor.execute(executor)() { bar }
        withSubscript[baz]() { blah }
        "#,
        );
    }
}
