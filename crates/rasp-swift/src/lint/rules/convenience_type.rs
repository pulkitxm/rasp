use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::declarations::{
    TypeDeclaration, is_in_protocol, is_type_member, is_unavailable, members_with_conditional,
};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeListSyntax, ClassDeclSyntax, DeclModifierListSyntax, InitializerDeclSyntax,
    StructDeclSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("convenience_type", check).opt_in();

const REASON: &str = "Types used for hosting only static members should be implemented as a caseless enum to avoid instantiation";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let structs = file.nodes::<StructDeclSyntax<'_>>().map(|node| *node);
    let classes = file.nodes::<ClassDeclSyntax<'_>>().map(|node| *node);
    for declaration in structs.chain(classes).filter_map(TypeDeclaration::new) {
        if is_convenience_type(declaration) && !is_in_protocol(declaration.node) {
            report.at(declaration.keyword.start_position(), REASON);
        }
    }
}

fn is_convenience_type(declaration: TypeDeclaration<'_>) -> bool {
    declaration.inheritance.is_none()
        && !has_attribute(declaration.attributes, "objc")
        && !has_attribute(declaration.attributes, "objcMembers")
        && !declaration.members.is_empty()
        && !members_with_conditional(declaration.members)
            .into_iter()
            .any(|member| needs_type(*member))
}

fn needs_type(member: Syntax<'_>) -> bool {
    match member.kind() {
        SyntaxKind::FunctionDecl | SyntaxKind::SubscriptDecl | SyntaxKind::VariableDecl => {
            let is_type_member = member
                .child_as::<DeclModifierListSyntax<'_>>(1)
                .is_some_and(is_type_member);
            let is_objc = member
                .child_as::<AttributeListSyntax<'_>>(0)
                .is_some_and(|attributes| has_attribute(attributes, "objc"));
            !is_type_member || is_objc
        }
        SyntaxKind::InitializerDecl => member
            .as_::<InitializerDeclSyntax<'_>>()
            .is_some_and(|initializer| !is_unavailable(initializer.attributes())),
        _ if TypeDeclaration::new(member).is_some() => false,
        _ => member.children().any(needs_type),
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "convenience_type";

    #[test]
    fn conditional_members_count() {
        let source = "class A {\n  static let a = 1\n#if DEBUG\n  let b = 1\n#endif\n}\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn variables_of_a_deinitializer_count() {
        let source = "class A { deinit { let b = 1 } }\nclass C { deinit { d() } }\n";
        assert_eq!(positions(RULE, source), [(2, 1)]);
    }

    #[test]
    fn nested_types_do_not_count() {
        assert_eq!(
            positions(RULE, "struct A { struct B { var c = 1 } }\n"),
            [(1, 1)]
        );
    }

    #[test]
    fn an_initializer_that_is_unavailable_somewhere_does_not_count() {
        let source = "struct A { @available(iOS, unavailable) init() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 1)]);
    }
}
