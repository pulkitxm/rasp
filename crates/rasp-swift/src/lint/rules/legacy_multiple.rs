use super::Rule;
use crate::lint::calls::is_zero;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExprSyntax, InfixOperatorExprSyntax};

pub const RULE: Rule = Rule::warning("legacy_multiple", check).opt_in();

const REASON: &str =
    "Prefer using the `isMultiple(of:)` function instead of using the remainder operator (`%`)";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        if !matches!(file.text(*comparison.operator()), "==" | "!=") {
            continue;
        }
        let left = comparison.left_operand();
        let right = comparison.right_operand();
        if let Some(position) =
            remainder(file, left, right).or_else(|| remainder(file, right, left))
        {
            report.at(position, REASON);
        }
    }
}

fn remainder(file: &File<'_>, value: ExprSyntax<'_>, zero: ExprSyntax<'_>) -> Option<usize> {
    let operator = value.as_::<InfixOperatorExprSyntax<'_>>()?.operator();
    (is_zero(zero) && file.text(*operator) == "%").then(|| operator.start_position())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_a_remainder_compared_with_zero() {
        assert_marked(
            "legacy_multiple",
            "",
            "a ↓% 2 == 0\na ↓% 2 != 0\na % 2 == 1\n0 + a % 2",
        );
    }
}
