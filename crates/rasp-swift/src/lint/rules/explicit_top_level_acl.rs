use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxVisitor,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("explicit_top_level_acl", check).opt_in();

const REASON: &str =
    "Top-level declarations should specify Access Control Level keywords explicitly";
const MODIFIERS: usize = 1;
const KEYWORD: usize = 2;

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    walk(&mut Visitor { report }, *file.root);
}

struct Visitor<'s, 'r, 'f> {
    report: &'s mut Report<'r, 'f>,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if needs_level(node) {
            self.check_declaration(node);
            return VisitorContinueKind::SkipChildren;
        }
        match node.kind() {
            SyntaxKind::ClosureExpr
            | SyntaxKind::CodeBlock
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::SubscriptDecl => VisitorContinueKind::SkipChildren,
            _ => VisitorContinueKind::VisitChildren,
        }
    }
}

impl Visitor<'_, '_, '_> {
    fn check_declaration(&mut self, declaration: Syntax<'_>) {
        if !has_level(declaration)
            && let Some(keyword) = declaration.child(KEYWORD)
        {
            self.report.at(keyword.start_position(), REASON);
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
        let source = "switch a {\ncase 1: let b = 1; if c { let d = 1 }\n}\n";
        assert_eq!(positions(RULE, source), [(2, 9)]);
    }
}
