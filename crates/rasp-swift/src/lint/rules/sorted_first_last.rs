use super::Rule;
use crate::lint::calls::called_before;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, MemberAccessExprSyntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("sorted_first_last", check).opt_in();

const REASON: &str = "Prefer using `min()` or `max()` over `sorted().first` or `sorted().last`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for access in file.nodes::<MemberAccessExprSyntax<'_>>() {
        if !matches!(access.decl_name().base_name().text(), "first" | "last")
            || access
                .parent()
                .is_some_and(|parent| parent.kind() == SyntaxKind::FunctionCallExpr)
        {
            continue;
        }
        if called_before(access, "sorted").is_some_and(has_simple_order) {
            report.at(access.start_position(), REASON);
        }
    }
}

fn has_simple_order(call: FunctionCallExprSyntax<'_>) -> bool {
    let arguments = call.arguments();
    arguments.is_empty()
        || arguments
            .only()
            .and_then(|argument| argument.label())
            .is_some_and(|label| label.text() == "by")
}
