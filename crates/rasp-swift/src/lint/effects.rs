use crate::syntax::{
    AttributedTypeSyntax, FunctionTypeSyntax, OptionalTypeSyntax, SyntaxCollection,
    TupleTypeSyntax, TypeSyntax,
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
