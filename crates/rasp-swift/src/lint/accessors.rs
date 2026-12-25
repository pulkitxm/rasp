use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, SubscriptDeclSyntax,
    SyntaxCollection,
};

pub fn accessors(block: AccessorBlockSyntax<'_>) -> Vec<AccessorDeclSyntax<'_>> {
    block
        .accessors()
        .as_::<AccessorDeclListSyntax<'_>>()
        .map(|list| list.iter().collect())
        .unwrap_or_default()
}

pub fn owner_kind(block: AccessorBlockSyntax<'_>) -> &'static str {
    let is_in_subscript = block
        .parent()
        .is_some_and(|parent| parent.is::<SubscriptDeclSyntax<'_>>());
    if is_in_subscript {
        "subscripts"
    } else {
        "properties"
    }
}
