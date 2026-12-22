use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::declarations::statements_with_conditional;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclModifierListSyntax, Syntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("explicit_top_level_acl", check).opt_in();

const REASON: &str =
    "Top-level declarations should specify Access Control Level keywords explicitly";
const MODIFIERS: usize = 1;
const KEYWORD: usize = 2;

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in statements_with_conditional(file.root.statements()) {
        if needs_level(statement)
            && !has_level(statement)
            && let Some(keyword) = statement.child(KEYWORD)
        {
            report.at(keyword.start_position(), REASON);
        }
    }
}

fn needs_level(statement: Syntax<'_>) -> bool {
    matches!(
        statement.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::VariableDecl
    )
}

fn has_level(statement: Syntax<'_>) -> bool {
    statement
        .child_as::<DeclModifierListSyntax<'_>>(MODIFIERS)
        .is_some_and(|modifiers| {
            modifiers
                .iter()
                .filter_map(|modifier| modifier.name().keyword())
                .any(|keyword| AccessLevel::from_keyword(keyword).is_some())
        })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "explicit_top_level_acl";

    #[test]
    fn the_level_of_a_setter_is_enough() {
        assert!(positions(RULE, "private(set) var a = 1\n").is_empty());
    }

    #[test]
    fn conditional_declarations_are_checked() {
        let source = "#if A\n@objc final class B {}\n#endif\n";
        assert_eq!(positions(RULE, source), [(2, 13)]);
    }
}
