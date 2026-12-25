use super::Rule;
use crate::lint::declarations::is_unavailable;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockSyntax, DeclReferenceExprSyntax, FunctionCallExprSyntax, FunctionDeclSyntax,
    IdentifierTypeSyntax, InitializerDeclSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("unavailable_function", check).opt_in();

const REASON: &str = "Unimplemented functions should be marked as unavailable";
const TERMINATING_FUNCTIONS: [&str; 3] = ["abort", "fatalError", "preconditionFailure"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if !never_returns(function)
            && !is_unavailable(function.attributes())
            && is_unimplemented(function.body())
        {
            report.at(function.func_keyword().start_position(), REASON);
        }
    }
    for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
        if !is_unavailable(initializer.attributes()) && is_unimplemented(initializer.body()) {
            report.at(initializer.init_keyword().start_position(), REASON);
        }
    }
}

fn never_returns(function: FunctionDeclSyntax<'_>) -> bool {
    function
        .signature()
        .return_clause()
        .and_then(|clause| clause.type_().as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|name| name.name().text() == "Never")
}

fn is_unimplemented(body: Option<CodeBlockSyntax<'_>>) -> bool {
    body.is_some_and(|body| {
        let terminates = body.statements().iter().any(|item| {
            item.item()
                .as_::<FunctionCallExprSyntax<'_>>()
                .and_then(|call| {
                    call.called_expression()
                        .as_::<DeclReferenceExprSyntax<'_>>()
                })
                .is_some_and(|called| TERMINATING_FUNCTIONS.contains(&called.base_name().text()))
        });
        terminates && !contains_return(*body)
    })
}

fn contains_return(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::ReturnStmt => true,
        SyntaxKind::ClosureExpr => false,
        _ => node.children().any(contains_return),
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "unavailable_function";

    #[test]
    fn only_statements_of_the_body_terminate() {
        assert!(positions(RULE, "func a() { do { fatalError() } }\n").is_empty());
        assert!(positions(RULE, "func a() { return fatalError() }\n").is_empty());
        assert_eq!(positions(RULE, "func a() { b(); abort() }\n"), [(1, 1)]);
    }

    #[test]
    fn a_return_in_a_closure_does_not_count() {
        let source = "func a() { let b = { return 1 }; fatalError() }\n";
        assert_eq!(positions(RULE, source), [(1, 1)]);
        let source = "func a() { func b() { return }; fatalError() }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
