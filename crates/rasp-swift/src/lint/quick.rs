use super::file::File;
use crate::syntax::{
    ClassDeclSyntax, DeclReferenceExprSyntax, FunctionCallExprSyntax, FunctionDeclSyntax, Keyword,
    Syntax, SyntaxCollection, SyntaxKind,
};

pub fn called_name<'a>(call: FunctionCallExprSyntax<'a>) -> Option<&'a str> {
    let called = call
        .called_expression()
        .as_::<DeclReferenceExprSyntax<'_>>()?;
    Some(called.base_name().text())
}

pub fn calls_in_specs<'a>(
    file: &File<'a>,
    names: &'static [&'static str],
) -> impl Iterator<Item = FunctionCallExprSyntax<'a>> {
    file.nodes::<FunctionCallExprSyntax<'_>>()
        .filter(|call| called_name(*call).is_some_and(|name| names.contains(&name)))
        .filter(|call| call.ancestors().all(is_overridden_scope))
}

fn is_overridden_scope(node: Syntax<'_>) -> bool {
    can_contain_specs(node)
        && node.as_::<FunctionDeclSyntax<'_>>().is_none_or(|function| {
            function
                .modifiers()
                .iter()
                .any(|modifier| modifier.name().keyword() == Some(Keyword::Override))
        })
}

pub fn can_contain_specs(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::ActorDecl
        | SyntaxKind::EnumDecl
        | SyntaxKind::ExtensionDecl
        | SyntaxKind::InitializerDecl
        | SyntaxKind::ProtocolDecl
        | SyntaxKind::StructDecl
        | SyntaxKind::SubscriptDecl
        | SyntaxKind::VariableDecl => false,
        SyntaxKind::ClassDecl => node
            .as_::<ClassDeclSyntax<'_>>()
            .is_some_and(|class| class.inheritance_clause().is_some()),
        SyntaxKind::FunctionDecl => node.as_::<FunctionDeclSyntax<'_>>().is_some_and(is_spec),
        _ => true,
    }
}

fn is_spec(function: FunctionDeclSyntax<'_>) -> bool {
    function.name().text() == "spec"
        && function
            .signature()
            .parameter_clause()
            .parameters()
            .is_empty()
}
