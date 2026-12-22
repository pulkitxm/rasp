use crate::syntax::{
    AttributedTypeSyntax, ClosureExprSyntax, ExprSyntax, FunctionTypeSyntax, OptionalTypeSyntax,
    SyntaxCollection, SyntaxKind, TupleExprSyntax, TupleTypeSyntax, TypeSyntax,
};

pub fn function_type(
    type_: TypeSyntax<'_>,
    allows_attributes: bool,
) -> Option<FunctionTypeSyntax<'_>> {
    let inner = if let Some(optional) = type_.as_::<OptionalTypeSyntax<'_>>() {
        optional.wrapped_type()
    } else if let Some(tuple) = type_.as_::<TupleTypeSyntax<'_>>() {
        tuple.elements().only()?.type_()
    } else if let Some(attributed) = type_.as_::<AttributedTypeSyntax<'_>>() {
        allows_attributes.then(|| attributed.base_type())?
    } else {
        return type_.as_();
    };
    function_type(inner, allows_attributes)
}

pub fn is_untyped_closure_or_nil(value: ExprSyntax<'_>) -> bool {
    if let Some(tuple) = value.as_::<TupleExprSyntax<'_>>() {
        let only = tuple.elements().only();
        return only.is_some_and(|element| is_untyped_closure_or_nil(element.expression()));
    }
    value.kind() == SyntaxKind::NilLiteralExpr
        || value.as_::<ClosureExprSyntax<'_>>().is_some_and(|closure| {
            closure
                .signature()
                .is_none_or(|signature| signature.effect_specifiers().is_none())
        })
}
