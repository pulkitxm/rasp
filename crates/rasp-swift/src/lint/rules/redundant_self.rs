use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scopes::{is_declared_around, is_local_name};
use crate::lint::swift_version;
use crate::lint::visible_names::Declarations;
use crate::syntax::{
    CatchClauseSyntax, ClosureExprSyntax, CodeBlockItemListSyntax, ConditionElementListSyntax,
    DeclReferenceExprSyntax, ExtensionDeclSyntax, FunctionCallExprSyntax, GuardStmtSyntax,
    IdentifierPatternSyntax, IdentifierTypeSyntax, IfExprSyntax, Keyword, MemberAccessExprSyntax,
    OptionalBindingConditionSyntax, OptionalTypeSyntax, Syntax, SyntaxCollection, SyntaxKind,
    SyntaxVisitor, TokenKind, TokenSyntax, TypeSyntax, VisitorContinueKind, WhileStmtSyntax, walk,
};

pub const RULE: Rule = Rule::warning("redundant_self", check)
    .opt_in()
    .with_aliases(&["redundant_self_in_closure"]);

const REASON: &str = "Explicit use of 'self' is not required";
const IMPLICIT_AFTER_WEAK: (u32, u32) = (5, 8);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut finder = Finder {
        keeps_in_initializers: options.bool("keep_in_initializers", false),
        checks_only_closures: options.bool("only_in_closures", true),
        ..Finder::default()
    };
    walk(&mut finder, *file.root);
    let mut allows_after_weak = None;
    for (access, is_after_weak, is_nested_in_weak) in finder.found {
        let start = access.start_position();
        report.at(start, REASON);
        if is_nested_in_weak {
            continue;
        }
        if is_after_weak
            && !(*allows_after_weak
                .get_or_insert_with(|| swift_version::is_at_least(file.path, IMPLICIT_AFTER_WEAK))
                && is_unwrapped(*access))
        {
            continue;
        }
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
    closures: Vec<Capture>,
    initializers: usize,
    found: Vec<(MemberAccessExprSyntax<'a>, bool, bool)>,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        self.declarations.enter(node);
        if is_type(node) {
            self.types.push(node);
        } else if let Some(closure) = node.as_::<ClosureExprSyntax<'_>>() {
            self.closures.push(capture_of_self(closure));
        } else if node.kind() == SyntaxKind::InitializerDecl {
            self.initializers += 1;
        } else if let Some(access) = node.as_::<MemberAccessExprSyntax<'_>>()
            && self.is_redundant(access)
        {
            let is_after_weak = self.closures.last() == Some(&Capture::Weak);
            let is_nested_in_weak = self
                .closures
                .iter()
                .rev()
                .skip(1)
                .any(|c| *c == Capture::Weak);
            self.found.push((access, is_after_weak, is_nested_in_weak));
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
            && !is_bound_implicitly(*access, name.trim_matches('`'))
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
            Some(capture) => *capture != Capture::No || is_in_value_type,
            None => !self.checks_only_closures,
        }
    }
}

fn is_bound_implicitly(access: Syntax<'_>, name: &str) -> bool {
    access.ancestors().any(|ancestor| match name {
        "newValue" | "oldValue" => matches!(
            ancestor.kind(),
            SyntaxKind::AccessorBlock | SyntaxKind::AccessorDecl
        ),
        "error" => ancestor
            .as_::<CatchClauseSyntax<'_>>()
            .is_some_and(|clause| clause.catch_items().is_empty()),
        _ => false,
    })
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    No,
    Strong,
    Weak,
}

fn capture_of_self(closure: ClosureExprSyntax<'_>) -> Capture {
    let captured = closure
        .signature()
        .and_then(|signature| signature.capture())
        .and_then(|clause| {
            clause
                .items()
                .iter()
                .find(|capture| capture.name().text() == "self")
        });
    match captured {
        Some(capture)
            if capture
                .specifier()
                .is_some_and(|specifier| specifier.specifier().text() == "weak") =>
        {
            Capture::Weak
        }
        Some(_) => Capture::Strong,
        None if is_called(closure) => Capture::Strong,
        None => Capture::No,
    }
}

fn is_unwrapped(access: Syntax<'_>) -> bool {
    let mut child = access;
    for parent in access.ancestors() {
        if let Some(list) = parent.as_::<CodeBlockItemListSyntax<'_>>() {
            let has_guard = list
                .iter()
                .take_while(|item| **item != child)
                .filter_map(|item| item.item().as_::<GuardStmtSyntax<'_>>())
                .any(|guard| binds_self(guard.conditions()));
            if has_guard {
                return true;
            }
        } else if let Some(branch) = parent.as_::<IfExprSyntax<'_>>() {
            if *branch.body() == child && binds_self(branch.conditions()) {
                return true;
            }
        } else if let Some(repeated) = parent.as_::<WhileStmtSyntax<'_>>() {
            if *repeated.body() == child && binds_self(repeated.conditions()) {
                return true;
            }
        } else if parent.is::<ClosureExprSyntax<'_>>() {
            return false;
        }
        child = parent;
    }
    false
}

fn binds_self(conditions: ConditionElementListSyntax<'_>) -> bool {
    conditions.iter().any(|element| {
        element
            .condition()
            .as_::<OptionalBindingConditionSyntax<'_>>()
            .and_then(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
            .is_some_and(|name| name.identifier().text().trim_matches('`') == "self")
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
    use crate::lint::config::Configuration;
    use crate::lint::fix;
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn a_closure_inside_a_weak_closure_keeps_self() {
        let source = "final class C { var p = 1\nfunc f() {\nesc { [weak self] in\nguard let self else { return }\nesc { [self] in print(self.p) }\n}\n}\n}\n";
        assert_eq!(fixed("redundant_self", source), source);
    }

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

    #[test]
    fn after_weak_self_needs_a_compiler_that_allows_it() {
        let source = "class A { func f() { b { [weak self] in\n guard let self else { return }\n self.c() } } }";
        let project = tempfile::tempdir().expect("a folder");
        let path = project.path().join("a.swift");
        let fix = |source: &str| {
            let config = Configuration::from_yaml("only_rules: [redundant_self]\n");
            fix(&path, source, &config.expect("a valid configuration")).expect("valid source")
        };
        assert_eq!(fix(source), source);
        let version = project.path().join(".swift-version");
        std::fs::write(&version, "5.7\n").expect("a version");
        assert_eq!(fix(source), source);
        std::fs::write(&version, "5.8\n").expect("a version");
        assert_eq!(fix(source), source.replace("self.c()", "c()"));
        let optional = "class A { func f() { b { [weak self] in self.map { _ in 1 } } } }";
        assert_eq!(fix(optional), optional);
    }

    #[test]
    fn keeps_self_before_an_implicit_binding() {
        for source in [
            "class A { var b: Int { get { 0 } set { run { [self] in self.newValue = newValue } } } }",
            "class A { var b = 0 { didSet { run { [self] in self.oldValue = 1 } } } }",
            "class A { func f() { do {} catch { run { [self] in self.error = error } } } }",
        ] {
            assert_eq!(fixed("redundant_self", source), source);
        }
    }
}
