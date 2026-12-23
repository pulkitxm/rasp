use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scopes::{is_conditional_member, is_declared_around, is_local_name};
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, DeclReferenceExprSyntax, EnumDeclSyntax, ExtensionDeclSyntax,
    IdentifierTypeSyntax, Keyword, MacroExpansionExprSyntax, MemberAccessExprSyntax,
    MemberTypeSyntax, PatternBindingSyntax, ProtocolDeclSyntax, StructDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, TokenSyntax, TypeAliasDeclSyntax, TypeAnnotationSyntax,
    TypeSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("prefer_self_in_static_references", check).opt_in();

const REASON: &str = "Use `Self` to refer to the surrounding type name";
const TYPE_DECLARATIONS: [SyntaxKind; 4] = [
    SyntaxKind::ClassDecl,
    SyntaxKind::EnumDecl,
    SyntaxKind::ExtensionDecl,
    SyntaxKind::StructDecl,
];

struct Scope<'a> {
    name: Vec<&'a str>,
    is_class: bool,
    is_fixable: bool,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut references = Vec::new();
    collect(*file.root, None, false, &mut references);
    for (name, reference, is_fixable) in references {
        let start = name.start_position();
        let end = reference.end_position_before_trailing_trivia();
        report.at(start, REASON);
        if is_fixable && is_replaceable(name) && file.comments_between(start, end).is_empty() {
            report.edit(start, start..end, "Self");
        }
    }
}

fn collect<'a>(
    node: Syntax<'a>,
    outer: Option<&Scope<'a>>,
    is_in_body: bool,
    references: &mut Vec<(TokenSyntax<'a>, Syntax<'a>, bool)>,
) {
    if node.kind() == SyntaxKind::ActorDecl {
        return;
    }
    let opened = opened_scope(node);
    let is_in_body = opened.is_none()
        && (is_in_body
            || matches!(
                node.kind(),
                SyntaxKind::AccessorBlock | SyntaxKind::CodeBlock
            ));
    let scope = opened.as_ref().map_or(outer, Option::as_ref);
    if let Some(scope) = scope {
        if is_extended_type(node) || is_skipped(node, scope, is_in_body) {
            return;
        }
        let is_fixable = scope.is_fixable;
        references
            .extend(reference(node, scope).map(|(name, reference)| (name, reference, is_fixable)));
    }
    for child in node.children() {
        collect(child, scope, is_in_body, references);
    }
}

fn opened_scope(node: Syntax<'_>) -> Option<Option<Scope<'_>>> {
    let mut is_fixable = true;
    let (name, members, is_class) = if let Some(class) = node.as_::<ClassDeclSyntax<'_>>() {
        is_fixable = has_modifier(class.modifiers(), Keyword::Final);
        (vec![class.name().text()], class.member_block(), true)
    } else if let Some(declaration) = node.as_::<StructDeclSyntax<'_>>() {
        let name = declaration.name().text();
        (vec![name], declaration.member_block(), false)
    } else if let Some(declaration) = node.as_::<EnumDeclSyntax<'_>>() {
        let name = declaration.name().text();
        (vec![name], declaration.member_block(), false)
    } else if let Some(extension) = node.as_::<ExtensionDeclSyntax<'_>>() {
        let Some(name) = type_name(extension.extended_type()) else {
            return Some(None);
        };
        is_fixable = false;
        (name, extension.member_block(), true)
    } else {
        return (node.kind() == SyntaxKind::ProtocolDecl).then_some(None);
    };
    let is_shadowed = members.members().iter().any(|member| {
        declared_type(*member.decl()).is_some_and(|declared| name == [declared.text()])
    });
    let scope = Scope {
        name,
        is_class,
        is_fixable,
    };
    Some((!is_shadowed).then_some(scope))
}

fn type_name(mut extended: TypeSyntax<'_>) -> Option<Vec<&str>> {
    let mut name = Vec::new();
    while let Some(member) = extended.as_::<MemberTypeSyntax<'_>>() {
        if member.generic_argument_clause().is_some() {
            return None;
        }
        name.push(member.name().text());
        extended = member.base_type();
    }
    let base = extended.as_::<IdentifierTypeSyntax<'_>>()?;
    name.push(base.name().text());
    name.reverse();
    (name.len() == 1 || base.generic_argument_clause().is_none()).then_some(name)
}

fn declared_type(declaration: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    if let Some(class) = declaration.as_::<ClassDeclSyntax<'_>>() {
        return Some(class.name());
    }
    if let Some(declaration) = declaration.as_::<StructDeclSyntax<'_>>() {
        return Some(declaration.name());
    }
    if let Some(declaration) = declaration.as_::<EnumDeclSyntax<'_>>() {
        return Some(declaration.name());
    }
    if let Some(actor) = declaration.as_::<ActorDeclSyntax<'_>>() {
        return Some(actor.name());
    }
    if let Some(protocol) = declaration.as_::<ProtocolDeclSyntax<'_>>() {
        return Some(protocol.name());
    }
    declaration
        .as_::<TypeAliasDeclSyntax<'_>>()
        .map(|alias| alias.name())
}

fn is_skipped(node: Syntax<'_>, scope: &Scope<'_>, is_in_body: bool) -> bool {
    match node.kind() {
        SyntaxKind::MacroExpansionExpr => {
            !scope.is_class
                || node
                    .as_::<MacroExpansionExprSyntax<'_>>()
                    .is_none_or(|expansion| expansion.macro_name().text() != "selector")
        }
        SyntaxKind::TypeAnnotation if !scope.is_class => {
            is_plain_stored_type(node.as_::<TypeAnnotationSyntax<'_>>())
        }
        SyntaxKind::Attribute => {
            scope.is_class
                && (!is_in_body || is_on(node, &[SyntaxKind::AccessorDecl]))
                && !is_on(node, &TYPE_DECLARATIONS)
        }
        SyntaxKind::InitializerClause => scope.is_class && is_member_value(node),
        SyntaxKind::MemberAccessExpr => {
            scope.is_class
                && node
                    .as_::<MemberAccessExprSyntax<'_>>()
                    .is_some_and(|access| access.decl_name().base_name().text() == "self")
        }
        SyntaxKind::CompositionType
        | SyntaxKind::FunctionParameterClause
        | SyntaxKind::GenericArgumentClause
        | SyntaxKind::GenericParameterClause
        | SyntaxKind::GenericWhereClause
        | SyntaxKind::ReturnClause
        | SyntaxKind::TypeAliasDecl
        | SyntaxKind::TypeAnnotation
        | SyntaxKind::TypeExpr => scope.is_class,
        _ => false,
    }
}

fn is_extended_type(node: Syntax<'_>) -> bool {
    node.parent()
        .and_then(|parent| parent.as_::<ExtensionDeclSyntax<'_>>())
        .is_some_and(|extension| *extension.extended_type() == node)
}

fn is_on(attribute: Syntax<'_>, declarations: &[SyntaxKind]) -> bool {
    attribute
        .parent()
        .and_then(Syntax::parent)
        .is_some_and(|parent| declarations.contains(&parent.kind()))
}

fn is_member_value(initializer: Syntax<'_>) -> bool {
    initializer
        .parent()
        .is_some_and(|parent| match parent.kind() {
            SyntaxKind::EnumCaseElement | SyntaxKind::EnumCaseParameter => true,
            _ => parent
                .as_::<PatternBindingSyntax<'_>>()
                .and_then(member_variable)
                .is_some(),
        })
}

fn is_plain_stored_type(annotation: Option<TypeAnnotationSyntax<'_>>) -> bool {
    let Some(annotation) = annotation else {
        return false;
    };
    annotation.type_().is::<IdentifierTypeSyntax<'_>>()
        && annotation
            .parent()
            .and_then(|binding| binding.as_::<PatternBindingSyntax<'_>>())
            .and_then(member_variable)
            .is_some_and(|variable| {
                variable
                    .bindings()
                    .only()
                    .is_none_or(|binding| binding.accessor_block().is_none())
            })
}

fn member_variable(binding: PatternBindingSyntax<'_>) -> Option<VariableDeclSyntax<'_>> {
    let variable = binding
        .parent()?
        .parent()?
        .as_::<VariableDeclSyntax<'_>>()?;
    (variable.parent()?.kind() == SyntaxKind::MemberBlockItem).then_some(variable)
}

fn reference<'a>(node: Syntax<'a>, scope: &Scope<'a>) -> Option<(TokenSyntax<'a>, Syntax<'a>)> {
    let (first, members) = scope.name.split_first()?;
    let name = base_name(node).filter(|name| name.text() == *first)?;
    let mut reference = node;
    for member in members {
        reference = reference
            .parent()
            .filter(|parent| accessed_member(*parent) == Some(member))?;
    }
    let parent = reference.parent()?.kind();
    let is_skipped = parent == SyntaxKind::GenericSpecializationExpr
        || scope.is_class && parent == SyntaxKind::FunctionCallExpr;
    (!is_skipped).then_some((name, reference))
}

fn base_name(node: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    if let Some(name) = node.as_::<IdentifierTypeSyntax<'_>>() {
        return name
            .generic_argument_clause()
            .is_none()
            .then(|| name.name());
    }
    let is_member =
        node.parent()?.kind() == SyntaxKind::MemberAccessExpr && node.index_in_parent() > 0;
    (!is_member)
        .then(|| node.as_::<DeclReferenceExprSyntax<'_>>())
        .flatten()
        .map(|reference| reference.base_name())
}

fn accessed_member(node: Syntax<'_>) -> Option<&str> {
    if let Some(access) = node.as_::<MemberAccessExprSyntax<'_>>() {
        return Some(access.decl_name().base_name().text());
    }
    node.as_::<MemberTypeSyntax<'_>>()
        .filter(|member| member.generic_argument_clause().is_none())
        .map(|member| member.name().text())
}

fn is_replaceable(name: TokenSyntax<'_>) -> bool {
    let is_out_of_scope = name.ancestors().any(|ancestor| {
        let Some(parent) = ancestor.parent() else {
            return false;
        };
        match ancestor.kind() {
            SyntaxKind::AttributeList => TYPE_DECLARATIONS.contains(&parent.kind()),
            SyntaxKind::IdentifierType => parent.kind() == SyntaxKind::Attribute,
            SyntaxKind::InheritanceClause => true,
            _ => parent.kind() == SyntaxKind::IfConfigClause && ancestor.index_in_parent() == 1,
        }
    });
    let follows_module = name
        .previous_token()
        .is_some_and(|previous| previous.text() == "::");
    let text = name.text().trim_matches('`');
    !is_out_of_scope
        && !follows_module
        && !is_local_name(*name, text)
        && !is_declared_around(*name, text)
        && !is_conditional_member(*name, text)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn matches_the_full_name_of_an_extended_type() {
        assert_marked(
            "prefer_self_in_static_references",
            "",
            "extension A.B {\n  func f() { ↓A.B.c(); A.c; B.c }\n}",
        );
    }

    #[test]
    fn ignores_a_shadowed_name() {
        assert_marked(
            "prefer_self_in_static_references",
            "",
            "struct A {\n  let b = A.c\n  struct A { }\n}",
        );
    }

    #[test]
    fn keeps_names_that_mean_something_else() {
        assert_eq!(
            fixed(
                "prefer_self_in_static_references",
                "struct A {\n  func f(A: Int) -> Int { A }\n}"
            ),
            "struct A {\n  func f(A: Int) -> Int { A }\n}"
        );
        assert_eq!(
            fixed("prefer_self_in_static_references", "struct A: B<A> { }"),
            "struct A: B<A> { }"
        );
    }

    #[test]
    fn keeps_the_name_of_another_type_with_the_same_name() {
        for source in [
            "struct A {\n  func f() { b(A.c); struct A { } }\n}",
            "struct A {\n  func f() { b(A.c); protocol A { } }\n}",
            "struct A {\n#if DEBUG\n  struct A { }\n#endif\n  func f() { b(A.c) }\n}",
        ] {
            assert_eq!(fixed("prefer_self_in_static_references", source), source);
        }
    }

    #[test]
    fn keeps_the_name_where_self_may_be_another_type() {
        for source in [
            "class B { static let a = 1; func f() -> Int { B.a } }",
            r#"struct S {}; extension S { static let a = 1; func f() -> Int { S.a } }"#,
        ] {
            assert_eq!(fixed("prefer_self_in_static_references", source), source);
        }
        assert_eq!(
            fixed(
                "prefer_self_in_static_references",
                "final class B { static let a = 1; func f() -> Int { B.a } }"
            ),
            "final class B { static let a = 1; func f() -> Int { Self.a } }"
        );
    }
}
