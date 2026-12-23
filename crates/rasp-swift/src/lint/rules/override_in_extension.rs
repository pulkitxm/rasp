use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::declarations::{
    is_declaration, members_with_conditional, statements_with_conditional,
};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClassDeclSyntax, DeclSyntax, ExtensionDeclSyntax, FunctionDeclSyntax, IdentifierTypeSyntax,
    Keyword, SyntaxKind, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("override_in_extension", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let classes: FxHashSet<_> = file
        .nodes::<ClassDeclSyntax<'_>>()
        .filter(|class| !class.ancestors().any(is_declaration))
        .map(|class| class.name().text())
        .collect();
    for item in statements_with_conditional(file.root.statements()) {
        if let Some(declaration) = item.as_() {
            check_member(declaration, report);
        }
    }
    for extension in file.nodes::<ExtensionDeclSyntax<'_>>() {
        let Some(name) = extension
            .extended_type()
            .as_::<IdentifierTypeSyntax<'_>>()
            .map(|type_| type_.name().text())
        else {
            continue;
        };
        let is_hidden = extension
            .ancestors()
            .any(|node| is_declaration(node) && node.kind() != SyntaxKind::ExtensionDecl);
        if is_hidden
            || classes.contains(name)
            || has_attribute(extension.attributes(), "implementation")
        {
            continue;
        }
        for member in members_with_conditional(extension.member_block().members()) {
            check_member(member, report);
        }
    }
}

fn check_member(member: DeclSyntax<'_>, report: &mut Report<'_, '_>) {
    let (modifiers, keyword) = if let Some(function) = member.as_::<FunctionDeclSyntax<'_>>() {
        (function.modifiers(), function.func_keyword())
    } else if let Some(variable) = member.as_::<VariableDeclSyntax<'_>>() {
        (variable.modifiers(), variable.binding_specifier())
    } else {
        return;
    };
    if has_modifier(modifiers, Keyword::Override) {
        report.at(
            keyword.start_position(),
            "Extensions shouldn't override declarations",
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "override_in_extension";

    #[test]
    fn nested_classes_do_not_allow_overriding() {
        let source = "class A { class B {} }\nextension B { override func c() {} }\n";
        assert_eq!(positions(RULE, source), [(2, 24)]);
    }

    #[test]
    fn functions_outside_of_a_type_cannot_override() {
        let source = "override func a() {}\n#if B\noverride var c = 1\n#endif\n";
        assert_eq!(positions(RULE, source), [(1, 10), (3, 10)]);
    }

    #[test]
    fn qualified_names_are_ignored() {
        assert!(positions(RULE, "extension A.B { override func c() {} }\n").is_empty());
    }
}
