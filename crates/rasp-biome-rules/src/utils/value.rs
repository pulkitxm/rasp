use biome_js_syntax::{
    AnyJsExpression, AnyJsFunction, AnyJsMemberExpression, JsCallExpression, JsSyntaxKind,
    JsSyntaxNode,
};
use biome_rowan::{AstNode, AstSeparatedList};

const ASK_YES_OR_NO: [&str; 7] = [
    "every",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "some",
];

/// Tells whether the code only asks if the value of an expression is true or false,
/// or does not read it at all, so that `null`, `undefined` and `false` mean the same.
pub(crate) fn is_only_asked_for_truth(expression: &JsSyntaxNode) -> bool {
    let mut node = expression.clone();
    while let Some(parent) = node.parent() {
        let is_first = parent.first_child().as_ref() == Some(&node);
        match parent.kind() {
            JsSyntaxKind::JS_IF_STATEMENT
            | JsSyntaxKind::JS_WHILE_STATEMENT
            | JsSyntaxKind::JS_DO_WHILE_STATEMENT
            | JsSyntaxKind::JS_FOR_STATEMENT
            | JsSyntaxKind::JS_EXPRESSION_STATEMENT
            | JsSyntaxKind::JSX_EXPRESSION_CHILD => return true,
            JsSyntaxKind::JS_UNARY_EXPRESSION => {
                return parent
                    .first_token()
                    .is_some_and(|token| matches!(token.text_trimmed(), "!" | "void"));
            }
            JsSyntaxKind::JS_CONDITIONAL_EXPRESSION | JsSyntaxKind::JS_SEQUENCE_EXPRESSION
                if is_first =>
            {
                return true;
            }
            JsSyntaxKind::JS_LOGICAL_EXPRESSION if is_first => match operator_of(&parent) {
                JsSyntaxKind::PIPE2 => return true,
                JsSyntaxKind::AMP2 => {}
                _ => return false,
            },
            JsSyntaxKind::JS_LOGICAL_EXPRESSION
            | JsSyntaxKind::JS_CONDITIONAL_EXPRESSION
            | JsSyntaxKind::JS_SEQUENCE_EXPRESSION
            | JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
            | JsSyntaxKind::JS_AWAIT_EXPRESSION => {}
            JsSyntaxKind::JS_CALL_ARGUMENT_LIST => {
                return parent
                    .grand_parent()
                    .and_then(JsCallExpression::cast)
                    .and_then(|call| call.callee().ok())
                    .is_some_and(|callee| callee.to_trimmed_text().text() == "Boolean");
            }
            JsSyntaxKind::JS_RETURN_STATEMENT | JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION => {
                return parent
                    .ancestors()
                    .find_map(AnyJsFunction::cast)
                    .is_some_and(|function| is_asked_by_a_list(&function));
            }
            _ => return false,
        }
        node = parent;
    }
    false
}

fn operator_of(logical: &JsSyntaxNode) -> JsSyntaxKind {
    logical
        .children_with_tokens()
        .find_map(|child| child.into_token())
        .map_or(JsSyntaxKind::EOF, |token| token.kind())
}

fn is_asked_by_a_list(function: &AnyJsFunction) -> bool {
    if function.async_token().is_some() || function.is_generator() {
        return false;
    }
    let Some(call) = function
        .syntax()
        .ancestors()
        .skip(1)
        .nth(2)
        .and_then(JsCallExpression::cast)
    else {
        return false;
    };
    let is_first = call
        .arguments()
        .ok()
        .and_then(|arguments| arguments.args().first()?.ok())
        .is_some_and(|argument| argument.syntax() == function.syntax());
    is_first
        && call
            .callee()
            .ok()
            .map(AnyJsExpression::into_syntax)
            .and_then(AnyJsMemberExpression::cast)
            .and_then(|member| member.member_name())
            .is_some_and(|name| ASK_YES_OR_NO.contains(&name.text()))
}
