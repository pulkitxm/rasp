use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scopes::{is_declared_around, is_local_name};
use crate::lint::visible_names::Declarations;
use crate::syntax::{
    ClosureExprSyntax, DeclReferenceExprSyntax, ExtensionDeclSyntax, FunctionCallExprSyntax,
    IdentifierTypeSyntax, Keyword, MemberAccessExprSyntax, OptionalTypeSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxVisitor, TokenKind, TokenSyntax, TypeSyntax,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("redundant_self", check)
    .opt_in()
    .with_aliases(&["redundant_self_in_closure"]);

const REASON: &str = "Explicit use of 'self' is not required";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut finder = Finder {
        keeps_in_initializers: options.bool("keep_in_initializers", false),
        checks_only_closures: options.bool("only_in_closures", true),
        ..Finder::default()
    };
    walk(&mut finder, *file.root);
    for access in finder.found {
        let start = access.start_position();
        report.at(start, REASON);
        let member = access.decl_name();
        let end = member.start_position();
        if !can_stand_alone(member) || !file.comments_between(start, end).is_empty() {
            continue;
        }
        let name = member.base_name();
        if is_reserved(name) {
            let end = name.end_position_before_trailing_trivia();
            report.edit(start, start..end, format!("`{}`", name.text()));
        } else {
            report.edit(start, start..end, "");
        }
    }
}

#[derive(Default)]
struct Finder<'a> {
    keeps_in_initializers: bool,
    checks_only_closures: bool,
    declarations: Declarations<'a>,
    types: Vec<Syntax<'a>>,
    closures: Vec<bool>,
    initializers: usize,
    found: Vec<MemberAccessExprSyntax<'a>>,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        self.declarations.enter(node);
        if is_type(node) {
            self.types.push(node);
        } else if let Some(closure) = node.as_::<ClosureExprSyntax<'_>>() {
            self.closures
                .push(captures_self(closure) || is_called(closure));
        } else if node.kind() == SyntaxKind::InitializerDecl {
            self.initializers += 1;
        } else if let Some(access) = node.as_::<MemberAccessExprSyntax<'_>>()
            && self.is_redundant(access)
        {
            self.found.push(access);
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        self.declarations.leave(node);
        if is_type(node) {
            self.types.pop();
        } else if node.is::<ClosureExprSyntax<'_>>() {
            self.closures.pop();
        } else if node.kind() == SyntaxKind::InitializerDecl {
            self.initializers -= 1;
        }
    }
}

impl Finder<'_> {
    fn is_redundant(&self, access: MemberAccessExprSyntax<'_>) -> bool {
        let is_on_self = access
            .base()
            .and_then(|base| base.as_::<DeclReferenceExprSyntax<'_>>())
            .is_some_and(|base| base.base_name().text() == "self");
        let name = access.decl_name().base_name().text();
        is_on_self
            && name != "init"
            && self.is_implicit_here()
            && !self.declarations.contains(name.trim_matches('`'))
            && !self.is_unwrapped_optional()
    }

    fn is_unwrapped_optional(&self) -> bool {
        self.declarations.contains("self")
            && self.types.last().is_some_and(|type_| {
                type_
                    .as_::<ExtensionDeclSyntax<'_>>()
                    .is_some_and(|extension| is_optional(extension.extended_type()))
            })
    }

    fn is_implicit_here(&self) -> bool {
        if self.keeps_in_initializers && self.initializers > 0 {
            return false;
        }
        let is_in_value_type = matches!(
            self.types.last().map(|type_| type_.kind()),
            Some(SyntaxKind::EnumDecl | SyntaxKind::StructDecl)
        );
        match self.closures.last() {
            Some(allows_implicit_self) => *allows_implicit_self || is_in_value_type,
            None => !self.checks_only_closures,
        }
    }
}

fn is_type(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
    )
}

fn is_optional(type_: TypeSyntax<'_>) -> bool {
    type_.is::<OptionalTypeSyntax<'_>>()
        || type_
            .as_::<IdentifierTypeSyntax<'_>>()
            .is_some_and(|type_| type_.name().text() == "Optional")
}

fn captures_self(closure: ClosureExprSyntax<'_>) -> bool {
    closure
        .signature()
        .and_then(|signature| signature.capture())
        .is_some_and(|clause| {
            clause
                .items()
                .iter()
                .any(|capture| capture.name().text() == "self")
        })
}

fn is_called(closure: ClosureExprSyntax<'_>) -> bool {
    closure
        .parent()
        .and_then(|parent| parent.as_::<FunctionCallExprSyntax<'_>>())
        .is_some_and(|call| *call.called_expression() == *closure)
}

fn can_stand_alone(member: DeclReferenceExprSyntax<'_>) -> bool {
    let token = member.base_name();
    let name = token.text().trim_matches('`');
    token.token_kind() != TokenKind::IntegerLiteral
        && !matches!(name, "init" | "self" | "Type" | "Protocol" | "await")
        && !is_local_name(*member, name)
        && !is_declared_around(*member, name)
}

fn is_reserved(name: TokenSyntax<'_>) -> bool {
    Keyword::from_text(name.text()).is_some_and(Keyword::is_lexer_classified)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_self_for_members_of_an_optional() {
        assert_marked(
            "redundant_self",
            "{only_in_closures: false}",
            "extension A? {\n  func f() {\n    guard let self else { return }\n    self.b()\n  }\n}",
        );
    }

    #[test]
    fn keeps_what_needs_self() {
        assert_eq!(
            fixed(
                "redundant_self",
                "class A { func f() { b { [x] in self.x() } } }"
            ),
            "class A { func f() { b { [x] in self.x() } } }"
        );
        assert_eq!(
            fixed("redundant_self", "class A { func f() { let x = self.x } }"),
            "class A { func f() { let x = self.x } }"
        );
    }

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed(
                "redundant_self",
                "class A { func f() { self /* why */ .x() } }"
            ),
            "class A { func f() { self /* why */ .x() } }"
        );
    }

    #[test]
    fn keeps_self_when_a_later_local_name_would_take_its_place() {
        for source in [
            "struct A { func f() { b { [self] in func g() { self.c }; let c = 1; g() } } }",
            "struct A { func f() { b { [self] in self.c()\n#if DEBUG\nfunc c() { }\n#endif\n} } }",
        ] {
            assert_eq!(fixed("redundant_self", source), source);
        }
    }
}
