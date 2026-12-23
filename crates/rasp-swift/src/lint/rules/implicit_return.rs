use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclSyntax, ClosureExprSyntax, CodeBlockItemListSyntax,
    FunctionDeclSyntax, InitializerDeclSyntax, Keyword, PatternBindingSyntax, ReturnStmtSyntax,
    SubscriptDeclSyntax, SyntaxCollection,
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
    let mut check = |statements: CodeBlockItemListSyntax<'_>| check_only(file, statements, report);
    if includes("closure") {
        file.nodes::<ClosureExprSyntax<'_>>()
            .for_each(|closure| check(closure.statements()));
    }
    if includes("function") {
        file.nodes::<FunctionDeclSyntax<'_>>()
            .filter_map(FunctionDeclSyntax::body)
            .for_each(|body| check(body.statements()));
    }
    if includes("getter") {
        file.nodes::<AccessorDeclSyntax<'_>>()
            .filter(|accessor| accessor.accessor_specifier().is_keyword(Keyword::Get))
            .filter_map(AccessorDeclSyntax::body)
            .for_each(|body| check(body.statements()));
        file.nodes::<PatternBindingSyntax<'_>>()
            .filter_map(|binding| getter(binding.accessor_block()?))
            .for_each(&mut check);
    }
    if includes("initializer") {
        file.nodes::<InitializerDeclSyntax<'_>>()
            .filter_map(InitializerDeclSyntax::body)
            .for_each(|body| check(body.statements()));
    }
    if includes("subscript") {
        file.nodes::<SubscriptDeclSyntax<'_>>()
            .filter_map(|declaration| getter(declaration.accessor_block()?))
            .for_each(&mut check);
    }
}

fn getter(block: AccessorBlockSyntax<'_>) -> Option<CodeBlockItemListSyntax<'_>> {
    block.accessors().as_()
}

fn check_only(
    file: &File<'_>,
    statements: CodeBlockItemListSyntax<'_>,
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
            fixed("implicit_return", "let a = { return(1) }"),
            "let a = { (1) }"
        );
        assert_eq!(
            fixed("implicit_return", "let a = { return /* why */ 1 }"),
            "let a = { /* why */ 1 }"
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
