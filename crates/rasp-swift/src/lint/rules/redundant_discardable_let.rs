use rustc_hash::FxHashMap;

use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclSyntax, FunctionDeclSyntax, IdentifierPatternSyntax, IdentifierTypeSyntax, Keyword,
    MacroExpansionExprSyntax, PatternBindingSyntax, SomeOrAnyTypeSyntax, Syntax, SyntaxCollection,
    SyntaxKind, TypeSyntax, VariableDeclSyntax, WildcardPatternSyntax,
};

pub const RULE: Rule = Rule::warning("redundant_discardable_let", check);

const REASON: &str =
    "Prefer `_ = foo()` over `let _ = foo()` when discarding a result from a function";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignores_views = options.bool("ignore_swiftui_view_bodies", false);
    let mut bodies = Bodies::default();
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !discards_a_value(variable) || ignores_views && is_in_view(*variable) {
            continue;
        }
        let start = variable.binding_specifier().start_position();
        let end = variable.bindings().start_position();
        report.at(start, REASON);
        if is_statement(variable)
            && !bodies.may_build_a_result(*variable)
            && file.comments_between(start, end).is_empty()
        {
            report.edit(start, start..end, "");
        }
    }
}

fn discards_a_value(variable: VariableDeclSyntax<'_>) -> bool {
    variable.binding_specifier().is_keyword(Keyword::Let)
        && !has_modifier(variable.modifiers(), Keyword::Async)
        && variable.bindings().only().is_some_and(|binding| {
            binding.pattern().is::<WildcardPatternSyntax<'_>>()
                && binding.type_annotation().is_none()
        })
}

fn is_statement(variable: VariableDeclSyntax<'_>) -> bool {
    variable.attributes().is_empty()
        && variable.modifiers().is_empty()
        && variable
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::CodeBlockItem)
}

#[derive(Default)]
struct Bodies {
    returns: FxHashMap<(SyntaxKind, usize), bool>,
}

impl Bodies {
    fn may_build_a_result(&mut self, node: Syntax<'_>) -> bool {
        node.ancestors()
            .take_while(|owner| owner.kind() != SyntaxKind::MemberBlock)
            .find_map(|owner| match owner.kind() {
                SyntaxKind::InitializerDecl | SyntaxKind::DeinitializerDecl => Some(false),
                SyntaxKind::AccessorDecl => {
                    let accessor = owner.as_::<AccessorDeclSyntax<'_>>()?;
                    let is_getter = accessor.accessor_specifier().is_keyword(Keyword::Get);
                    Some(is_getter && !self.returns(owner))
                }
                SyntaxKind::FunctionDecl => {
                    let function = owner.as_::<FunctionDeclSyntax<'_>>()?;
                    let has_result = function.signature().return_clause().is_some();
                    Some(has_result && !self.returns(owner))
                }
                SyntaxKind::ClosureExpr | SyntaxKind::AccessorBlock => Some(!self.returns(owner)),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn returns(&mut self, owner: Syntax<'_>) -> bool {
        *self
            .returns
            .entry((owner.kind(), owner.start_position()))
            .or_insert_with(|| returns(owner))
    }
}

fn returns(owner: Syntax<'_>) -> bool {
    owner.children().any(|child| match child.kind() {
        SyntaxKind::ReturnStmt => true,
        SyntaxKind::AccessorBlock
        | SyntaxKind::AccessorDecl
        | SyntaxKind::ClosureExpr
        | SyntaxKind::FunctionDecl
        | SyntaxKind::MemberBlock => false,
        _ => returns(child),
    })
}

fn is_in_view(node: Syntax<'_>) -> bool {
    node.ancestors().find_map(is_view_scope).unwrap_or_default()
}

fn is_view_scope(node: Syntax<'_>) -> Option<bool> {
    let parent = node.parent()?;
    match node.kind() {
        SyntaxKind::AccessorBlock => Some(is_view_property(parent)),
        SyntaxKind::CodeBlock => is_view_function(parent).then_some(true),
        SyntaxKind::ClosureExpr => Some(is_preview(parent)),
        _ => None,
    }
}

fn is_view_property(owner: Syntax<'_>) -> bool {
    owner
        .as_::<PatternBindingSyntax<'_>>()
        .is_some_and(|binding| {
            is_named_like_a_view(binding)
                && binding
                    .type_annotation()
                    .is_some_and(|annotation| is_some_view(annotation.type_()))
        })
}

fn is_named_like_a_view(binding: PatternBindingSyntax<'_>) -> bool {
    let name = binding
        .pattern()
        .as_::<IdentifierPatternSyntax<'_>>()
        .map(|pattern| pattern.identifier().text());
    match name {
        Some("body") => true,
        Some("previews") => binding
            .ancestors()
            .find_map(|node| node.as_::<VariableDeclSyntax<'_>>())
            .is_some_and(|variable| has_modifier(variable.modifiers(), Keyword::Static)),
        _ => false,
    }
}

fn is_view_function(owner: Syntax<'_>) -> bool {
    owner
        .as_::<FunctionDeclSyntax<'_>>()
        .is_some_and(|function| {
            has_attribute(function.attributes(), "ViewBuilder")
                && function
                    .signature()
                    .return_clause()
                    .is_some_and(|clause| is_some_view(clause.type_()))
        })
}

fn is_preview(owner: Syntax<'_>) -> bool {
    owner
        .as_::<MacroExpansionExprSyntax<'_>>()
        .is_some_and(|expansion| expansion.macro_name().text() == "Preview")
}

fn is_some_view(type_: TypeSyntax<'_>) -> bool {
    type_
        .as_::<SomeOrAnyTypeSyntax<'_>>()
        .filter(|type_| type_.some_or_any_specifier().is_keyword(Keyword::Some))
        .and_then(|type_| type_.constraint().as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|name| name.name().text() == "View")
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "redundant_discardable_let";
    const VIEWS: &str = "redundant_discardable_let: {ignore_swiftui_view_bodies: true}";

    #[test]
    fn keeps_a_comment_after_the_keyword() {
        let source = "let /* a */ _ = f()";
        assert_eq!(positions(RULE, "", source), [(1, Some(1))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn repairs_only_statements() {
        for source in ["struct A { let _ = f() }", "@a let _ = f()"] {
            assert_eq!(positions(RULE, "", source).len(), 1);
            assert_eq!(fixed(RULE, "", source), source);
        }
        assert_eq!(fixed(RULE, "", "let   _ = f()"), "_ = f()");
    }

    #[test]
    fn knows_the_names_of_view_properties() {
        for (source, count) in [
            ("var body: some View { let _ = f() }", 0),
            ("var body: some View { get { let _ = f() } }", 0),
            ("static var previews: some View { let _ = f() }", 0),
            ("var previews: some View { let _ = f() }", 1),
            ("var other: some View { let _ = f() }", 1),
            ("var body: any View { let _ = f() }", 1),
            ("var body: some View { V { let _ = f() } }", 1),
        ] {
            assert_eq!(positions(RULE, VIEWS, source).len(), count, "{source}");
        }
    }

    #[test]
    fn a_body_that_may_belong_to_a_result_builder_keeps_the_keyword() {
        for source in [
            "@B func f() -> Int { let _ = g() }",
            "@B var a: Int { let _ = g() }",
            "@B var a: Int { get { let _ = g() } }",
            "f { let _ = g() }",
            "f { let _ = g { return 1 } }",
            "f { var a: Int { return 1 }; let _ = g() }",
            "f { var a: Int { get { return 1 } }; let _ = g() }",
        ] {
            assert_eq!(positions(RULE, "", source).len(), 1, "{source}");
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn a_body_without_a_result_or_with_a_return_loses_the_keyword() {
        for source in [
            "func f() { let _ = g() }",
            "struct A { init() { let _ = g() } }",
            "func f() -> Int { let _ = g(); return 1 }",
            "var a: Int { set { let _ = g() } }",
            "f { let _ = g(); return 1 }",
        ] {
            assert_eq!(fixed(RULE, "", source), source.replace("let _", "_"));
        }
    }
}
