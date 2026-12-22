use crate::syntax::{
    BooleanLiteralExprSyntax, DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax,
    IdentifierTypeSyntax, LabeledExprSyntax, MemberAccessExprSyntax, StructDeclSyntax, Syntax,
    SyntaxCollection,
};

pub fn is_in_view(node: Syntax<'_>) -> bool {
    node.ancestors()
        .find_map(Syntax::as_::<StructDeclSyntax<'_>>)
        .and_then(|type_| type_.inheritance_clause())
        .is_some_and(|clause| {
            clause.inherited_types().iter().any(|inherited| {
                inherited
                    .type_()
                    .as_::<IdentifierTypeSyntax<'_>>()
                    .is_some_and(|type_| type_.name().text() == "View")
            })
        })
}

pub fn is_named(expression: ExprSyntax<'_>, name: &str) -> bool {
    expression
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|reference| reference.base_name().text() == name)
}

pub fn is_member(expression: ExprSyntax<'_>, names: &[&str]) -> bool {
    expression
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|member| names.contains(&member.decl_name().base_name().text()))
}

pub fn modifier_name<'a>(call: FunctionCallExprSyntax<'a>) -> Option<&'a str> {
    let member = call
        .called_expression()
        .as_::<MemberAccessExprSyntax<'a>>()?;
    Some(member.decl_name().base_name().text())
}

pub fn labelled<'a>(call: FunctionCallExprSyntax<'a>, name: &str) -> Option<ExprSyntax<'a>> {
    call.arguments()
        .iter()
        .find(|argument| argument.label().is_some_and(|label| label.text() == name))
        .map(LabeledExprSyntax::expression)
}

pub fn hides_content(call: FunctionCallExprSyntax<'_>) -> bool {
    let is_hidden = match modifier_name(call) {
        Some("accessibilityHidden") => {
            let first = call.arguments().first();
            first.map(LabeledExprSyntax::expression)
        }
        Some("accessibility") => labelled(call, "hidden"),
        _ => None,
    };
    is_hidden
        .and_then(|value| value.as_::<BooleanLiteralExprSyntax<'_>>())
        .is_some_and(|value| value.literal().text() == "true")
}
