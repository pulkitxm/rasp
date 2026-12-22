use rustc_hash::{FxHashMap, FxHashSet};

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierSyntax, FunctionDeclSyntax, IdentifierPatternSyntax, IdentifierTypeSyntax,
    InheritanceClauseSyntax, Keyword, PatternSyntax, ProtocolDeclSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxNode, SyntaxVisitor, TuplePatternSyntax, VariableDeclSyntax,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("strict_fileprivate", check).opt_in();

const REASON: &str = "`fileprivate` should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut modifiers = file
        .nodes::<DeclModifierSyntax<'_>>()
        .filter(|modifier| modifier.name().is_keyword(Keyword::Fileprivate))
        .peekable();
    if modifiers.peek().is_none() {
        return;
    }
    let mut protocols = Protocols::default();
    walk(&mut protocols, *file.root);
    for modifier in modifiers {
        if modifier.detail().is_some() || !protocols.require(*modifier) {
            report.at(modifier.start_position(), REASON);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Member<'a> {
    Function(&'a str),
    Variable(&'a str),
}

#[derive(Default)]
struct Protocols<'a> {
    requirements: FxHashMap<&'a str, FxHashSet<Member<'a>>>,
    latest: Option<&'a str>,
}

impl<'a> SyntaxVisitor<'a> for Protocols<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(protocol) = node.as_::<ProtocolDeclSyntax<'_>>() {
            let name = protocol.name().text();
            self.requirements.entry(name).or_default();
            self.latest = Some(name);
        } else if is_type(node.kind()) {
            return VisitorContinueKind::SkipChildren;
        } else if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>() {
            self.add(Member::Function(function.name().text()));
            return VisitorContinueKind::SkipChildren;
        } else if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            for binding in variable.bindings().iter() {
                if binding.accessor_block().is_some()
                    && let Some(name) = identifier(binding.pattern())
                {
                    self.add(Member::Variable(name));
                }
            }
            return VisitorContinueKind::SkipChildren;
        }
        VisitorContinueKind::VisitChildren
    }
}

impl<'a> Protocols<'a> {
    fn add(&mut self, member: Member<'a>) {
        if let Some(latest) = self.latest {
            self.requirements.entry(latest).or_default().insert(member);
        }
    }

    fn require(&self, modifier: Syntax<'a>) -> bool {
        let Some(declaration) = modifier.parent().and_then(Syntax::parent) else {
            return false;
        };
        let members = declared_members(declaration);
        declaration
            .ancestors()
            .find(|ancestor| {
                is_type(ancestor.kind()) || ancestor.kind() == SyntaxKind::ProtocolDecl
            })
            .filter(|ancestor| ancestor.kind() != SyntaxKind::ProtocolDecl)
            .into_iter()
            .flat_map(inherited_types)
            .filter_map(|name| self.requirements.get(name))
            .any(|requirements| members.iter().any(|member| requirements.contains(member)))
    }
}

const fn is_type(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::StructDecl
    )
}

fn inherited_types<'a>(declaration: Syntax<'a>) -> impl Iterator<Item = &'a str> {
    declaration
        .children()
        .find_map(|child| child.as_::<InheritanceClauseSyntax<'a>>())
        .into_iter()
        .flat_map(|clause| clause.inherited_types().iter().collect::<Vec<_>>())
        .filter_map(|inherited| {
            Some(
                inherited
                    .type_()
                    .as_::<IdentifierTypeSyntax<'a>>()?
                    .name()
                    .text(),
            )
        })
}

fn declared_members<'a>(declaration: Syntax<'a>) -> Vec<Member<'a>> {
    if let Some(function) = FunctionDeclSyntax::cast(declaration) {
        return vec![Member::Function(function.name().text())];
    }
    let Some(variable) = VariableDeclSyntax::cast(declaration) else {
        return Vec::new();
    };
    variable
        .bindings()
        .iter()
        .flat_map(|binding| names(binding.pattern()))
        .map(Member::Variable)
        .collect()
}

fn names(pattern: PatternSyntax<'_>) -> Vec<&str> {
    pattern.as_::<TuplePatternSyntax<'_>>().map_or_else(
        || identifier(pattern).into_iter().collect(),
        |tuple| {
            tuple
                .elements()
                .iter()
                .filter_map(|element| identifier(element.pattern()))
                .collect()
        },
    )
}

fn identifier(pattern: PatternSyntax<'_>) -> Option<&str> {
    pattern
        .as_::<IdentifierPatternSyntax<'_>>()
        .map(|pattern| pattern.identifier().text())
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn members_that_a_protocol_of_the_file_requires_are_accepted() {
        let source = "protocol P { func f(); var x: Int { get } }\nstruct S: P {\n  fileprivate func f() {}\n  fileprivate var x = 1\n  fileprivate func x() {}\n}\n";
        assert_eq!(positions("strict_fileprivate", source), [(5, 3)]);
    }

    #[test]
    fn restricted_setters_are_always_reported() {
        let source =
            "protocol P { var x: Int { get } }\nstruct S: P {\n  fileprivate(set) var x = 1\n}\n";
        assert_eq!(positions("strict_fileprivate", source), [(3, 3)]);
    }
}
