use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    BooleanLiteralExprSyntax, DeclReferenceExprSyntax, FunctionCallExprSyntax, Keyword,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("discouraged_assert", check).opt_in();

const REASON: &str =
    "Prefer `assertionFailure()` and/or `preconditionFailure()` over `assert(false)`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if is_assert(call) && is_always_false(call) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn is_assert(call: FunctionCallExprSyntax<'_>) -> bool {
    call.called_expression()
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|called| called.base_name().text() == "assert")
}

fn is_always_false(call: FunctionCallExprSyntax<'_>) -> bool {
    call.arguments()
        .first()
        .filter(|argument| argument.label().is_none())
        .and_then(|argument| argument.expression().as_::<BooleanLiteralExprSyntax<'_>>())
        .is_some_and(|literal| literal.literal().is_keyword(Keyword::False))
}
