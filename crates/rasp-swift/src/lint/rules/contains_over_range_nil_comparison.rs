use super::Rule;
use crate::lint::calls::{as_call, called_member};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionCallExprSyntax, InfixOperatorExprSyntax, NilLiteralExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("contains_over_range_nil_comparison", check).opt_in();

const REASON: &str = "Prefer `contains` over `range(of:) != nil` and `range(of:) == nil`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        if !matches!(file.text(*comparison.operator()), "==" | "!=")
            || !comparison.right_operand().is::<NilLiteralExprSyntax<'_>>()
        {
            continue;
        }
        if let Some(call) = as_call(comparison.left_operand()).filter(|call| is_range_of(*call)) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn is_range_of(call: FunctionCallExprSyntax<'_>) -> bool {
    called_member(call).is_some_and(|name| name.text() == "range")
        && call
            .arguments()
            .only()
            .and_then(|argument| argument.label())
            .is_some_and(|label| label.text() == "of")
}
