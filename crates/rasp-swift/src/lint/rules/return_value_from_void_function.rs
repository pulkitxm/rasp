use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, FunctionDeclSyntax, IdentifierTypeSyntax, ReturnClauseSyntax, ReturnStmtSyntax,
    SyntaxCollection, SyntaxKind, TupleTypeSyntax,
};

pub const RULE: Rule = Rule::warning("return_value_from_void_function", check).opt_in();

const REASON: &str = "Returning values from Void functions should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<ReturnStmtSyntax<'_>>() {
        if value_in_void_function(statement).is_some() {
            report.at(statement.start_position(), REASON);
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
    fn keeps_returns_that_only_types_could_split() {
        for source in [
            "func f() {\n  return cast(())\n}",
            "func f() {\n  log()\n  return { print(1) }()\n}",
        ] {
            assert_eq!(fixed("return_value_from_void_function", source), source);
        }
    }
}
