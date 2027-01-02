use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsExpression, JsCallExpression, JsNewExpression, JsParenthesizedExpression, T,
};
use biome_rowan::AstNode;

fn does_member_contains_call_expression(expr: &AnyJsExpression) -> Option<bool> {
    let mut current_node = expr.clone();

    loop {
        current_node = current_node.omit_parentheses();

        if let Some(static_member_expr) = current_node.as_js_static_member_expression() {
            current_node = static_member_expr.object().ok()?.clone();
        } else if current_node.as_js_call_expression().is_some() {
            return Some(true);
        } else {
            return None;
        }
    }
}

pub fn convert_call_expression_to_new_expression(
    expr: &JsCallExpression,
) -> Option<JsNewExpression> {
    let mut callee = expr.callee().ok()?;
    let leading_trivia_pieces = callee.syntax().first_leading_trivia()?.pieces();

    // To use `new` keyword, we need to wrap the callee in parentheses if it contains a call expression.
    // Example: `foo().bar()` -> `new (foo().bar())`
    if !JsParenthesizedExpression::can_cast(callee.syntax().kind())
        && does_member_contains_call_expression(&callee).is_some()
    {
        callee = AnyJsExpression::JsParenthesizedExpression(make::js_parenthesized_expression(
            make::token(T!['(']),
            callee,
            make::token(T![')']),
        ));
    }

    let new_token = make::token(T![new])
        .with_leading_trivia_pieces(leading_trivia_pieces)
        .with_trailing_space();

    callee = callee.with_leading_trivia_pieces([])?;

    Some(
        make::js_new_expression(new_token, callee)
            .with_arguments(expr.arguments().ok()?)
            .build(),
    )
}
