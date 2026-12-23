use super::Rule;
use crate::lint::declarations::enclosing_type;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclSyntax, AttributeListSyntax, ClosureExprSyntax,
    CodeBlockItemListSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword,
    PatternBindingSyntax, ReturnStmtSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection,
    SyntaxKind,
};

pub const RULE: Rule = Rule::warning("implicit_return", check).opt_in();

const KINDS: [&str; 5] = ["closure", "function", "getter", "initializer", "subscript"];
const REASON: &str = "Prefer implicit returns in closures, functions and getters";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let included = options.names("included", &KINDS);
    let includes = |kind: &str| {
        included
            .as_ref()
            .is_none_or(|kinds| kinds.iter().any(|name| name == kind))
    };
    let mut check = |statements: CodeBlockItemListSyntax<'_>, is_fixable: bool| {
        check_only(file, statements, is_fixable, report);
    };
    if includes("closure") {
        file.nodes::<ClosureExprSyntax<'_>>()
            .for_each(|closure| check(closure.statements(), false));
    }
    if includes("function") {
        for function in file.nodes::<FunctionDeclSyntax<'_>>() {
            if let Some(body) = function.body() {
                check(body.statements(), has_no_result_builder(*function));
            }
        }
    }
    if includes("getter") {
        for accessor in file
            .nodes::<AccessorDeclSyntax<'_>>()
            .filter(|accessor| accessor.accessor_specifier().is_keyword(Keyword::Get))
        {
            if let Some(body) = accessor.body() {
                let is_plain = accessor.attributes().is_empty()
                    && owner_of(*accessor).is_some_and(has_no_result_builder);
                check(body.statements(), is_plain);
            }
        }
        for binding in file.nodes::<PatternBindingSyntax<'_>>() {
            if let Some(statements) = binding.accessor_block().and_then(getter) {
                let is_plain = owner_of(*binding).is_some_and(has_no_result_builder);
                check(statements, is_plain);
            }
        }
    }
    if includes("initializer") {
        for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
            if let Some(body) = initializer.body() {
                check(body.statements(), has_no_result_builder(*initializer));
            }
        }
    }
    if includes("subscript") {
        for declaration in file.nodes::<SubscriptDeclSyntax<'_>>() {
            if let Some(statements) = declaration.accessor_block().and_then(getter) {
                check(statements, has_no_result_builder(*declaration));
            }
        }
    }
}

fn owner_of(node: Syntax<'_>) -> Option<Syntax<'_>> {
    node.ancestors().find(|ancestor| {
        matches!(
            ancestor.kind(),
            SyntaxKind::SubscriptDecl | SyntaxKind::VariableDecl
        )
    })
}

fn has_no_result_builder(declaration: Syntax<'_>) -> bool {
    let has_attributes = declaration
        .children()
        .find_map(|child| child.as_::<AttributeListSyntax<'_>>())
        .is_some_and(|attributes| !attributes.is_empty());
    let is_member = declaration
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem);
    !has_attributes
        && !(is_member
            && enclosing_type(declaration).is_some_and(|owner| owner.inheritance.is_some()))
}

fn getter(block: AccessorBlockSyntax<'_>) -> Option<CodeBlockItemListSyntax<'_>> {
    block.accessors().as_()
}

fn check_only(
    file: &File<'_>,
    statements: CodeBlockItemListSyntax<'_>,
    is_fixable: bool,
    report: &mut Report<'_, '_>,
) {
    let Some(returned) = statements
        .only()
        .and_then(|statement| statement.item().as_::<ReturnStmtSyntax<'_>>())
    else {
        return;
    };
    let keyword = returned.return_keyword();
    let start = keyword.start_position();
    report.at(start, REASON);
    if !is_fixable {
        return;
    }
    let end = keyword.end_position_before_trailing_trivia();
    let blank =
        returned.expression().is_some() && file.source[end..].starts_with([' ', '\n', '\t']);
    report.edit(start, start..end + usize::from(blank), "");
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn removes_only_the_keyword_and_blanks() {
        assert_eq!(
            fixed("implicit_return", "func a() -> Int { return(1) }"),
            "func a() -> Int { (1) }"
        );
        assert_eq!(
            fixed("implicit_return", "func a() -> Int { return /* why */ 1 }"),
            "func a() -> Int { /* why */ 1 }"
        );
    }

    #[test]
    fn keeps_a_return_that_a_result_builder_would_read_differently() {
        for source in [
            "build { return [1] }",
            "@Wrap var x: String { return \"a\" }",
            "struct V: P { var body: String { return \"a\" } }",
            "extension V: P { func f() -> Int { return 1 } }",
        ] {
            assert_eq!(fixed("implicit_return", source), source);
        }
        assert_eq!(
            fixed(
                "implicit_return",
                "struct V: P { func f() { func g() -> Int { return 1 } } }"
            ),
            "struct V: P { func f() { func g() -> Int { 1 } } }"
        );
    }

    #[test]
    fn checks_only_the_included_kinds() {
        assert_marked(
            "implicit_return",
            "{included: function}",
            "let a = { return 1 }\nfunc b() -> Int { ↓return 1 }",
        );
    }
}
