use super::Rule;
use crate::lint::calls::{as_call, called_member};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{InfixOperatorExprSyntax, NilLiteralExprSyntax};

pub const RULE: Rule = Rule::warning("contains_over_first_not_nil", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        if !matches!(file.text(*comparison.operator()), "==" | "!=")
            || !comparison.right_operand().is::<NilLiteralExprSyntax<'_>>()
        {
            continue;
        }
        let Some(call) = as_call(comparison.left_operand()) else {
            continue;
        };
        if let Some("first" | "firstIndex") = called_member(call).map(|name| name.text()) {
            let name = called_member(call).map_or("", |name| name.text());
            report.at(
                call.start_position(),
                format!("Prefer `contains` over `{name}(where:) != nil`"),
            );
        }
    }
}
