use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::declarations::{qualified_name, type_declarations};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExtensionDeclSyntax, Syntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("no_grouping_extension", check).opt_in();

const REASON: &str = "Extensions shouldn't be used to group code within the same source file";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let types: FxHashSet<_> = type_declarations(file)
        .filter(|declaration| is_groupable(declaration.node))
        .map(|declaration| qualified_name(file, declaration.node, file.text(declaration.name)))
        .collect();
    if types.is_empty() {
        return;
    }
    for extension in file.nodes::<ExtensionDeclSyntax<'_>>() {
        if extension.generic_where_clause().is_none()
            && !extension.ancestors().any(hides_types)
            && types.contains(file.text(*extension.extended_type()))
        {
            report.at(extension.extension_keyword().start_position(), REASON);
        }
    }
}

fn is_groupable(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::StructDecl
    ) && !node.ancestors().any(hides_types)
}

fn hides_types(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::AccessorBlock
            | SyntaxKind::ClosureExpr
            | SyntaxKind::CodeBlock
            | SyntaxKind::ProtocolDecl
    ) || node
        .as_::<ExtensionDeclSyntax<'_>>()
        .is_some_and(|extension| extension.generic_where_clause().is_some())
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "no_grouping_extension";

    #[test]
    fn types_are_known_by_their_qualified_name() {
        let source = "extension A { extension B { class C {} } }\nextension A.B.C {}\n";
        assert_eq!(positions(RULE, source), [(2, 1)]);
        assert!(positions(RULE, "struct A { class B {} }\nextension B {}\n").is_empty());
    }

    #[test]
    fn types_of_constrained_extensions_are_ignored() {
        let source = "extension A where B: C { struct D {} }\nextension A.D {}\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn local_types_are_ignored() {
        let source = "func a() { class B {} }\nextension B {}\n";
        assert!(positions(RULE, source).is_empty());
    }
}
