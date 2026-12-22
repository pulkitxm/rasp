use super::Rule;
use crate::lint::attributes::has_private_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    IdentifierPatternSyntax, Keyword, Syntax, SyntaxCollection, SyntaxKind, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("prefixed_toplevel_constant", check).opt_in();

const REASON: &str = "Top-level constants should be prefixed by `k`";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let only_private = options.bool("only_private", false);
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !variable.binding_specifier().is_keyword(Keyword::Let)
            || (only_private && !has_private_modifier(variable.modifiers()))
            || variable.ancestors().any(is_scope)
        {
            continue;
        }
        for binding in variable.bindings().iter() {
            if let Some(name) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>()
                && !name.identifier().text().starts_with('k')
            {
                report.at(name.start_position(), REASON);
            }
        }
    }
}

fn is_scope(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::AccessorBlock
            | SyntaxKind::ClosureExpr
            | SyntaxKind::CodeBlock
            | SyntaxKind::MemberBlock
            | SyntaxKind::VariableDecl
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "prefixed_toplevel_constant";

    #[test]
    fn constants_of_a_top_level_switch_are_checked() {
        let source = "switch a {\ncase 1: let b = 1; if c { let d = 1 }\n}\n";
        assert_eq!(positions(RULE, source), [(2, 13)]);
    }

    #[test]
    fn a_private_setter_is_not_private() {
        let source = "private(set) let a = 1\nfileprivate let b = 1\n";
        assert_eq!(
            positions_with(RULE, "{only_private: true}", source),
            [(2, 17)]
        );
    }
}
