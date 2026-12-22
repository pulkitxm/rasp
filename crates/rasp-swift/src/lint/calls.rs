use crate::syntax::{
    ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax, SyntaxCollection, TokenSyntax,
    TupleExprSyntax,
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
