use super::file::File;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    StringLiteralExprSyntax, StringSegmentSyntax, SyntaxCollection, TokenSyntax, TupleExprSyntax,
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

fn is_empty_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .and_then(|literal| literal.segments().only())
        .and_then(|segment| segment.as_::<StringSegmentSyntax<'_>>())
        .is_some_and(|segment| segment.content().text().is_empty())
}
