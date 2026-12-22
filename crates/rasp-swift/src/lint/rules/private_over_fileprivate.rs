use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, Keyword, Syntax, SyntaxCollection, SyntaxKind, SyntaxVisitor,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("private_over_fileprivate", check);

const REASON: &str = "Prefer `private` over `fileprivate` declarations";

struct Visitor {
    validates_extensions: bool,
    found: Vec<std::ops::Range<usize>>,
}

impl<'a> SyntaxVisitor<'a> for Visitor {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        let is_declaration = match node.kind() {
            SyntaxKind::ExtensionDecl => self.validates_extensions,
            SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::VariableDecl => true,
            SyntaxKind::InitializerDecl | SyntaxKind::SubscriptDecl => false,
            _ => return VisitorContinueKind::VisitChildren,
        };
        let modifiers = node
            .children()
            .find_map(|child| child.as_::<DeclModifierListSyntax<'_>>());
        if let Some(modifiers) = modifiers
            && is_declaration
        {
            self.check(modifiers);
        }
        VisitorContinueKind::SkipChildren
    }
}

impl Visitor {
    fn check(&mut self, modifiers: DeclModifierListSyntax<'_>) {
        let modifier = modifiers
            .iter()
            .find(|modifier| modifier.name().is_keyword(Keyword::Fileprivate));
        if let Some(modifier) = modifier {
            let start = modifier.start_position();
            self.found.push(start..start + modifier.name().text().len());
        }
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut visitor = Visitor {
        validates_extensions: options.bool("validate_extensions", false),
        found: Vec::new(),
    };
    walk(&mut visitor, *file.root);
    for range in visitor.found {
        report.at(range.start, REASON);
        report.edit(range.start, range, "private");
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::fixed;

    const RULE: &str = "private_over_fileprivate";

    #[test]
    fn keeps_the_getter_of_a_property_with_a_private_setter() {
        assert_eq!(
            fixed(RULE, "", "public fileprivate(set) var a = 1"),
            "public private(set) var a = 1"
        );
    }

    #[test]
    fn checks_extensions_on_request() {
        let source = "fileprivate extension A { fileprivate func f() {} }";
        assert_eq!(fixed(RULE, "", source), source);
        assert_eq!(
            fixed(
                RULE,
                "private_over_fileprivate: {validate_extensions: true}",
                source
            ),
            "private extension A { fileprivate func f() {} }"
        );
    }
}
