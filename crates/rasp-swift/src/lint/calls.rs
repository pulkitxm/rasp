use super::file::File;
use crate::syntax::{
    BinaryOperatorExprSyntax, DeclReferenceExprSyntax, ExprSyntax, ForceUnwrapExprSyntax,
    FunctionCallExprSyntax, IntegerLiteralExprSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, StringLiteralExprSyntax, StringSegmentSyntax,
    SubscriptCallExprSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenSyntax, TupleExprSyntax,
};

pub fn as_call(expression: ExprSyntax<'_>) -> Option<FunctionCallExprSyntax<'_>> {
    let inner = match expression.as_::<TupleExprSyntax<'_>>() {
        Some(tuple) => tuple.elements().only()?.expression(),
        None => expression,
    };
    inner.as_()
}

pub fn called_member(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    let called = call
        .called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()?;
    Some(called.decl_name().base_name())
}

pub fn calls_without_message<'a>(
    file: &File<'a>,
    function: &str,
) -> impl Iterator<Item = FunctionCallExprSyntax<'a>> {
    file.nodes::<FunctionCallExprSyntax<'_>>()
        .filter(move |call| {
            call.called_expression()
                .as_::<DeclReferenceExprSyntax<'_>>()
                .is_some_and(|called| called.base_name().text() == function)
        })
        .filter(|call| {
            call.arguments().is_empty()
                || call
                    .arguments()
                    .only()
                    .is_some_and(|argument| is_empty_string(argument.expression()))
        })
}

pub fn is_empty_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .and_then(|literal| literal.segments().only())
        .and_then(|segment| segment.as_::<StringSegmentSyntax<'_>>())
        .is_some_and(|segment| segment.content().text().is_empty())
}

pub fn called_before<'a>(
    access: MemberAccessExprSyntax<'a>,
    method: &str,
) -> Option<FunctionCallExprSyntax<'a>> {
    access
        .base()
        .and_then(as_call)
        .filter(|call| called_member(*call).is_some_and(|name| name.text() == method))
}

pub fn is_zero(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<IntegerLiteralExprSyntax<'_>>()
        .is_some_and(|literal| {
            let text = literal.literal().text();
            let digits = ["0x", "0b", "0o"]
                .iter()
                .find_map(|prefix| text.strip_prefix(prefix))
                .unwrap_or(text);
            digits.bytes().all(|byte| matches!(byte, b'0' | b'_'))
        })
}

pub fn compared_literals<'a>(file: &File<'a>) -> impl Iterator<Item = (usize, ExprSyntax<'a>)> {
    file.nodes::<BinaryOperatorExprSyntax<'_>>()
        .filter(|operator| matches!(operator.operator().text(), "==" | "!="))
        .filter_map(|operator| {
            let before = operator.previous_sibling()?;
            let after = operator.next_sibling()?;
            Some((
                before.end_position_before_trailing_trivia(),
                leftmost_literal(after)?,
            ))
        })
}

fn leftmost_literal(expression: Syntax<'_>) -> Option<ExprSyntax<'_>> {
    match expression.kind() {
        SyntaxKind::MemberAccessExpr | SyntaxKind::SubscriptCallExpr => {
            expression.child(0).and_then(leftmost_literal)
        }
        _ => expression.as_(),
    }
}

pub fn called_node(node: Syntax<'_>) -> Option<Syntax<'_>> {
    node.child(match node.kind() {
        SyntaxKind::ForceUnwrapExpr => ForceUnwrapExprSyntax::EXPRESSION,
        SyntaxKind::FunctionCallExpr => FunctionCallExprSyntax::CALLED_EXPRESSION,
        SyntaxKind::MemberAccessExpr => MemberAccessExprSyntax::BASE,
        SyntaxKind::OptionalChainingExpr => OptionalChainingExprSyntax::EXPRESSION,
        SyntaxKind::SubscriptCallExpr => SubscriptCallExprSyntax::CALLED_EXPRESSION,
        _ => return None,
    })
}
