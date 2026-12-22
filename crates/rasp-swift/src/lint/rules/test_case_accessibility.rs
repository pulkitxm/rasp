use super::Rule;
use crate::lint::access::level_modifier;
use crate::lint::attributes::{has_modifier, has_private_modifier};
use crate::lint::declarations::{is_type_member, members_with_conditional};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::test_classes::TestParents;
use crate::syntax::{
    DeclModifierListSyntax, DeclSyntax, FunctionDeclSyntax, IdentifierPatternSyntax, Keyword,
    Syntax, SyntaxCollection, SyntaxKind, TokenSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("test_case_accessibility", check).opt_in();

const REASON: &str = "Test cases should only contain private non-test members";
const MODIFIERS: usize = 1;

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let prefixes = options.strings("allowed_prefixes").unwrap_or_default();
    for class in TestParents::new(options).top_level_children(file) {
        for member in members_with_conditional(class.member_block().members()) {
            if let Some(position) = position_to_report(member, &prefixes) {
                report.at(position, REASON);
                make_private(*member, position, report);
            }
        }
    }
}

fn position_to_report(member: DeclSyntax<'_>, prefixes: &[String]) -> Option<usize> {
    let is_allowed = |name: &str| prefixes.iter().any(|prefix| name.starts_with(prefix));
    if let Some(function) = member.as_::<FunctionDeclSyntax<'_>>() {
        let is_visible = !has_modifier(function.modifiers(), Keyword::Override)
            && !has_private_modifier(function.modifiers())
            && !is_test_method(function)
            && !is_allowed(function.name().text());
        return is_visible.then(|| function.start_position());
    }
    if let Some(variable) = member.as_::<VariableDeclSyntax<'_>>() {
        let is_visible = !has_modifier(variable.modifiers(), Keyword::Override)
            && !has_private_modifier(variable.modifiers())
            && variable_names(variable)
                .any(|name| !is_allowed(name) && !is_test_list(variable, name));
        return is_visible.then(|| variable.binding_specifier().start_position());
    }
    let (modifiers, keyword, name) = named_type(member)?;
    let is_visible = !has_private_modifier(modifiers) && !is_allowed(name.text());
    is_visible.then(|| keyword.start_position())
}

fn is_test_method(function: FunctionDeclSyntax<'_>) -> bool {
    let parameters = function.signature().parameter_clause().parameters();
    function.name().text().starts_with("test")
        && parameters.is_empty()
        && !is_type_member(function.modifiers())
}

fn is_test_list(variable: VariableDeclSyntax<'_>, name: &str) -> bool {
    name == "allTests" && is_type_member(variable.modifiers())
}

fn variable_names<'a>(variable: VariableDeclSyntax<'a>) -> impl Iterator<Item = &'a str> {
    variable.bindings().iter().filter_map(|binding| {
        let name = binding.pattern().as_::<IdentifierPatternSyntax<'_>>()?;
        Some(name.identifier().text())
    })
}

fn named_type(
    member: DeclSyntax<'_>,
) -> Option<(DeclModifierListSyntax<'_>, TokenSyntax<'_>, TokenSyntax<'_>)> {
    let is_named_type = matches!(
        member.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::TypeAliasDecl
    );
    if !is_named_type {
        return None;
    }
    Some((
        member.child_as(MODIFIERS)?,
        member.child_as(MODIFIERS + 1)?,
        member.child_as(MODIFIERS + 2)?,
    ))
}

fn make_private(member: Syntax<'_>, position: usize, report: &mut Report<'_, '_>) {
    let level = member
        .child_as::<DeclModifierListSyntax<'_>>(MODIFIERS)
        .and_then(level_modifier);
    if let Some((_, modifier)) = level {
        let start = modifier.start_position();
        let end = modifier.end_position_before_trailing_trivia();
        report.edit(position, start..end, "private");
    } else {
        let start = member
            .as_::<FunctionDeclSyntax<'_>>()
            .map_or(position, start_after_attributes);
        report.edit(position, start..start, "private ");
    }
}

fn start_after_attributes(function: FunctionDeclSyntax<'_>) -> usize {
    function.modifiers().iter().next().map_or_else(
        || function.func_keyword().start_position(),
        |modifier| modifier.start_position(),
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "test_case_accessibility";

    #[test]
    fn test_methods_have_no_parameters_and_are_not_static() {
        let source = "class A: XCTestCase {\nfunc testB() {}\nfunc testC(d: Int) {}\nstatic func testE() {}\n}\n";
        assert_eq!(positions(RULE, source), [(3, 1), (4, 1)]);
    }

    #[test]
    fn prefixes_apply_to_every_kind_of_member() {
        let source =
            "class A: XCTestCase {\nfunc bC() {}\nlet bD = 1\nenum bE {}\nlet bF = 1, g = 1\n}\n";
        let options = "{allowed_prefixes: [b]}";
        assert_eq!(positions_with(RULE, options, source), [(5, 1)]);
    }

    #[test]
    fn an_explicit_level_is_replaced() {
        assert_eq!(
            fixed(
                RULE,
                "class A: XCTestCase {\n@objc public func b() {}\npublic let c = 1\n}\n"
            ),
            "class A: XCTestCase {\n@objc private func b() {}\nprivate let c = 1\n}\n"
        );
    }

    #[test]
    fn a_missing_level_is_added() {
        assert_eq!(
            fixed(
                RULE,
                "class A: XCTestCase {\n@objc func b() {}\nstatic let c = 1\n}\n"
            ),
            "class A: XCTestCase {\n@objc private func b() {}\nstatic private let c = 1\n}\n"
        );
    }
}
