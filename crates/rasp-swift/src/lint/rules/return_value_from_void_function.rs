use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemListSyntax, ExprSyntax, FunctionDeclSyntax, IdentifierTypeSyntax,
    ReturnClauseSyntax, ReturnStmtSyntax, Syntax, SyntaxCollection, SyntaxKind, TupleTypeSyntax,
};

pub const RULE: Rule = Rule::warning("return_value_from_void_function", check).opt_in();

const REASON: &str = "Returning values from Void functions should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<ReturnStmtSyntax<'_>>() {
        let Some(value) = value_in_void_function(statement) else {
            continue;
        };
        report.at(statement.start_position(), REASON);
        let mut lists = statement.ancestors().filter_map(Syntax::as_);
        if lists.next().is_some_and(ends_with_a_finding) && !lists.any(ends_with_a_finding) {
            split_statement(file, statement, value, report);
        }
    }
}

fn value_in_void_function(statement: ReturnStmtSyntax<'_>) -> Option<ExprSyntax<'_>> {
    let owner = statement.ancestors().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::FunctionDecl
                | SyntaxKind::InitializerDecl
                | SyntaxKind::DeinitializerDecl
                | SyntaxKind::AccessorBlock
                | SyntaxKind::ClosureExpr
        )
    })?;
    let function = owner.as_::<FunctionDeclSyntax<'_>>()?;
    function
        .signature()
        .return_clause()
        .is_none_or(is_void)
        .then(|| statement.expression())?
}

fn is_void(clause: ReturnClauseSyntax<'_>) -> bool {
    let returned = clause.type_();
    returned
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|name| name.name().text() == "Void")
        || returned
            .as_::<TupleTypeSyntax<'_>>()
            .is_some_and(|tuple| tuple.elements().is_empty())
}

fn ends_with_a_finding(list: CodeBlockItemListSyntax<'_>) -> bool {
    list.last()
        .and_then(|item| item.item().as_::<ReturnStmtSyntax<'_>>())
        .and_then(value_in_void_function)
        .is_some()
}

fn split_statement(
    file: &File<'_>,
    statement: ReturnStmtSyntax<'_>,
    value: ExprSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let start = statement.start_position();
    let first_comment = file.comments_between(start, value.start_position()).first();
    let kept = first_comment.map_or(value.start_position(), |comment| comment.start);
    report.edit(start, start..kept, "");

    let before = &file.source[statement.position()..start];
    let indent = before.rsplit_once('\n').map_or("", |(_, line)| {
        &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
    });
    let end = value.end_position();
    let trailing = &file.source[value.end_position_before_trailing_trivia()..end];
    let semicolon = statement.next_token().filter(|token| {
        token.text() == ";"
            && file.source[token.end_position()..].starts_with(['\r', '\n'])
            && file.comments_between(end, token.end_position()).is_empty()
    });
    let end = end..semicolon.map_or(end, |token| token.end_position());
    report.edit(start, end, format!("\n{indent}return{trailing}"));
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn covers_subscripts_of_local_types() {
        assert_marked(
            "return_value_from_void_function",
            "",
            "func f() {\n  struct A { subscript(a: Int) -> Int { return 1 } }\n}",
        );
    }

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed(
                "return_value_from_void_function",
                "func f() {\n  return /* why */ g()\n}"
            ),
            "func f() {\n  /* why */ g()\n  return\n}"
        );
    }
}
