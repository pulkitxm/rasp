use super::Rule;
use crate::lint::calls::called_member;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ArrayExprSyntax, FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("flatmap_over_map_reduce", check).opt_in();

const REASON: &str = "Prefer `flatMap` over `map` followed by `reduce([], +)`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if called_member(call).is_some_and(|name| name.text() == "reduce")
            && joins_collections(file, call)
        {
            report.at(call.start_position(), REASON);
        }
    }
}

fn joins_collections(file: &File<'_>, call: FunctionCallExprSyntax<'_>) -> bool {
    let arguments = call.arguments();
    arguments.len() == 2
        && arguments
            .first()
            .and_then(|initial| initial.expression().as_::<ArrayExprSyntax<'_>>())
            .is_some_and(|array| array.elements().is_empty())
        && arguments
            .last()
            .is_some_and(|operator| file.text(*operator.expression()) == "+")
}
