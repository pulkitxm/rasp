use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{InfixOperatorExprSyntax, Syntax};

pub const RULE: Rule = Rule::warning("identical_operands", check).opt_in();

const REASON: &str = "Comparing two identical operands is likely a mistake";
const OPERATORS: [&str; 8] = ["==", "!=", "===", "!==", ">", ">=", "<", "<="];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        let left = comparison.left_operand();
        if OPERATORS.contains(&file.text(*comparison.operator()))
            && has_same_tokens(*left, *comparison.right_operand())
        {
            report.at(left.start_position(), REASON);
        }
    }
}

fn has_same_tokens(left: Syntax<'_>, right: Syntax<'_>) -> bool {
    left.tokens()
        .map(|token| token.text())
        .eq(right.tokens().map(|token| token.text()))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn compares_the_text_between_operators() {
        assert_marked(
            "identical_operands",
            "",
            "↓a.b == a.b\n↓f(1) < f(1)\na.b == a.c\na = a",
        );
    }
}
