use super::Rule;
use crate::lint::access::AccessLevel;
use crate::lint::declarations::TypeDeclaration;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, Syntax, SyntaxKind, SyntaxVisitor, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("explicit_acl", check).opt_in();

const REASON: &str = "All declarations should specify Access Control Level keywords explicitly";
const MODIFIERS: usize = 1;
const KEYWORD: usize = 2;

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut visitor = Visitor {
        report,
        scopes: Vec::new(),
    };
    walk(&mut visitor, *file.root);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Checked,
    MembersHaveLevel,
    Ignored,
}

struct Visitor<'s, 'r, 'f> {
    report: &'s mut Report<'r, 'f>,
    scopes: Vec<Scope>,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(declaration) = TypeDeclaration::new(node) {
            return self.visit_type(declaration);
        }
        match node.kind() {
            SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::VariableDecl => {
                self.check_declaration(node);
                VisitorContinueKind::SkipChildren
            }
            SyntaxKind::ClosureExpr | SyntaxKind::CodeBlock => VisitorContinueKind::SkipChildren,
            _ => VisitorContinueKind::VisitChildren,
        }
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if has_scope(node) {
            self.scopes.pop();
        }
    }
}

impl Visitor<'_, '_, '_> {
    fn visit_type(&mut self, declaration: TypeDeclaration<'_>) -> VisitorContinueKind {
        let is_extension = declaration.node.kind() == SyntaxKind::ExtensionDecl;
        if !is_extension {
            self.check_declaration(declaration.node);
        }
        if !has_scope(declaration.node) {
            return VisitorContinueKind::SkipChildren;
        }
        let scope = match AccessLevel::explicit(declaration.modifiers) {
            _ if self.scopes.last() == Some(&Scope::Ignored) => Scope::Ignored,
            Some(AccessLevel::Private | AccessLevel::Fileprivate) => Scope::Ignored,
            Some(_) if is_extension => Scope::MembersHaveLevel,
            _ => Scope::Checked,
        };
        self.scopes.push(scope);
        VisitorContinueKind::VisitChildren
    }

    fn check_declaration(&mut self, node: Syntax<'_>) {
        let is_checked = self
            .scopes
            .last()
            .is_none_or(|scope| *scope == Scope::Checked);
        if !is_checked {
            return;
        }
        let has_level = node
            .child_as::<DeclModifierListSyntax<'_>>(MODIFIERS)
            .is_some_and(|modifiers| AccessLevel::explicit(modifiers).is_some());
        if let Some(keyword) = node.child(KEYWORD)
            && !has_level
        {
            self.report.at(keyword.start_position(), REASON);
        }
    }
}

fn has_scope(node: Syntax<'_>) -> bool {
    node.kind() != SyntaxKind::ProtocolDecl && TypeDeclaration::new(node).is_some()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "explicit_acl";

    #[test]
    fn a_private_scope_covers_all_nested_types() {
        let source = "private class A { public class B { func c() {} } }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn the_level_of_an_extension_covers_only_its_members() {
        let source = "public extension A { func b() {}; class C { func d() {} } }\n";
        assert_eq!(positions(RULE, source), [(1, 45)]);
    }

    #[test]
    fn local_declarations_are_ignored() {
        let source = "internal let a = { class B { let c = 1 } }\nif d { let e = 1 }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
