use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::declarations::TypeDeclaration;
use crate::lint::file::File;
use crate::lint::modifiers::remove_modifier;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclModifierListSyntax, DeclModifierSyntax, Keyword, Syntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("redundant_final", check).opt_in();

const MODIFIERS: usize = 1;

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for modifier in file.nodes::<DeclModifierSyntax<'_>>() {
        if modifier.name().is_keyword(Keyword::Final) && is_redundant(modifier) {
            report.at(modifier.start_position(), "`final` is redundant");
            remove_modifier(modifier, file, report);
        }
    }
}

fn is_redundant(modifier: DeclModifierSyntax<'_>) -> bool {
    let Some(declaration) = modifier.parent().and_then(|list| list.parent()) else {
        return false;
    };
    match declaration.kind() {
        SyntaxKind::ActorDecl => true,
        SyntaxKind::FunctionDecl | SyntaxKind::SubscriptDecl | SyntaxKind::VariableDecl => {
            declaration
                .ancestors()
                .find_map(TypeDeclaration::new)
                .is_some_and(|parent| is_final(parent.node))
        }
        _ => false,
    }
}

fn is_final(type_: Syntax<'_>) -> bool {
    type_.kind() == SyntaxKind::ActorDecl
        || (type_.kind() == SyntaxKind::ClassDecl
            && type_
                .child_as::<DeclModifierListSyntax<'_>>(MODIFIERS)
                .is_some_and(|modifiers| has_modifier(modifiers, Keyword::Final)))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "redundant_final";

    #[test]
    fn members_of_nested_types_belong_to_the_nested_type() {
        let source = "final class A { class B { final func c() {} } }\n";
        assert!(positions(RULE, source).is_empty());
        let source = "class A { actor B { final func c() {} } }\n";
        assert_eq!(positions(RULE, source), [(1, 21)]);
    }

    #[test]
    fn the_correction_keeps_comments() {
        assert_eq!(
            fixed(RULE, "actor A { final /* b */ func c() {} }\n"),
            "actor A { /* b */ func c() {} }\n"
        );
    }
}
