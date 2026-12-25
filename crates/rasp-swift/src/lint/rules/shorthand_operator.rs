use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AssignmentExprSyntax, BinaryOperatorExprSyntax, FunctionDeclSyntax, InfixOperatorExprSyntax,
    Syntax,
};

pub const RULE: Rule = Rule::error("shorthand_operator", check);

const REASON: &str =
    "Prefer shorthand operators (+=, -=, *=, /=) over doing the operation and assigning";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for assignment in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        if repeats_target(assignment) && !is_in_shorthand_operator(*assignment) {
            report.at(assignment.start_position(), REASON);
        }
    }
}

fn repeats_target(assignment: InfixOperatorExprSyntax<'_>) -> bool {
    assignment.operator().is::<AssignmentExprSyntax<'_>>()
        && assignment
            .right_operand()
            .as_::<InfixOperatorExprSyntax<'_>>()
            .is_some_and(|value| {
                has_shorthand(value)
                    && value.left_operand().trimmed_description()
                        == assignment.left_operand().trimmed_description()
            })
}

fn has_shorthand(value: InfixOperatorExprSyntax<'_>) -> bool {
    value
        .operator()
        .as_::<BinaryOperatorExprSyntax<'_>>()
        .is_some_and(|operator| matches!(operator.operator().text(), "+" | "-" | "*" | "/"))
}

fn is_in_shorthand_operator(node: Syntax<'_>) -> bool {
    node.ancestors()
        .filter_map(|ancestor| ancestor.as_::<FunctionDeclSyntax<'_>>())
        .any(|function| matches!(function.name().text(), "+=" | "-=" | "*=" | "/="))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "shorthand_operator";

    #[test]
    fn the_target_must_be_the_whole_left_side() {
        assert_marked(RULE, "", "↓a = a + b * c");
        assert_marked(RULE, "", "a = a - b - c");
        assert_marked(RULE, "", "a = b + a");
        assert_marked(RULE, "", "self.a = a + 1");
    }

    #[test]
    fn comments_around_the_target_do_not_matter() {
        assert_marked(RULE, "", "↓a[1].b /* c */ =\n  /* d */ a[1].b /* e */ + 1");
    }

    #[test]
    fn definitions_of_shorthand_operators_are_ignored() {
        assert_marked(
            RULE,
            "",
            "func *= (a: inout A, b: A) { let c = { a = a * b } }",
        );
        assert_marked(RULE, "", "func * (a: inout A, b: A) { ↓a = a * b }");
    }
}
