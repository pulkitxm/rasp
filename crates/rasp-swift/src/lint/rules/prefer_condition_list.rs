use super::Rule;
use crate::lint::declarations::declares_function;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ConditionElementSyntax, ExprSyntax, FunctionCallExprSyntax, InfixOperatorExprSyntax, Syntax,
    SyntaxCollection, TupleExprSyntax,
};

pub const RULE: Rule = Rule::warning("prefer_condition_list", check).opt_in();

const REASON: &str = "Prefer a condition list over chaining conditions with '&&'";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for element in file.folded_nodes::<ConditionElementSyntax<'_>>() {
        let Some(condition) = element.condition().as_::<ExprSyntax<'_>>() else {
            continue;
        };
        report_operators(file, condition, report);
        if !declares_function(file, "&&") {
            split_element(file, condition, report);
        }
    }
}

fn report_operators(file: &File<'_>, condition: ExprSyntax<'_>, report: &mut Report<'_, '_>) {
    let inner = in_parentheses(condition).unwrap_or(condition);
    if let Some(and) = as_and(file, inner) {
        report.at(and.operator().start_position(), REASON);
        report_operators(file, and.left_operand(), report);
    }
}

fn split_element(file: &File<'_>, condition: ExprSyntax<'_>, report: &mut Report<'_, '_>) {
    let inner = in_parentheses(condition).unwrap_or(condition);
    let Some(and) = as_and(file, inner) else {
        return;
    };
    let position = and.operator().start_position();
    if inner != condition {
        remove_parentheses(file, condition, inner, position, report);
    }
    split(file, and, report);
}

fn split(file: &File<'_>, and: InfixOperatorExprSyntax<'_>, report: &mut Report<'_, '_>) {
    let position = and.operator().start_position();
    let start = and.left_operand().end_position_before_trailing_trivia();
    let end = and.operator().end_position_before_trailing_trivia();
    if file.comments_between(start, end).is_empty() {
        split_operand(file, and.left_operand(), position, report);
        report.edit(position, start..end, ",");
        split_operand(file, and.right_operand(), position, report);
    }
}

fn split_operand(
    file: &File<'_>,
    operand: ExprSyntax<'_>,
    position: usize,
    report: &mut Report<'_, '_>,
) {
    let mut inner = operand;
    while let Some(expression) = in_parentheses(inner) {
        inner = expression;
    }
    if has_trailing_closure(operand) {
        let start = operand.start_position();
        let end = operand.end_position_before_trailing_trivia();
        report.edit(position, start..start, "(");
        report.edit(position, end..end, ")");
    } else if inner != operand {
        if contains_trailing_closure(*inner) {
            return;
        }
        remove_parentheses(file, operand, inner, position, report);
    }
    if let Some(and) = as_and(file, inner) {
        split(file, and, report);
    }
}

fn remove_parentheses(
    file: &File<'_>,
    outer: ExprSyntax<'_>,
    inner: ExprSyntax<'_>,
    position: usize,
    report: &mut Report<'_, '_>,
) {
    let start = outer.start_position();
    let end = outer.end_position_before_trailing_trivia();
    let mut opening = start..inner.start_position();
    let mut closing = inner.end_position_before_trailing_trivia()..end;
    let has_comments = [&opening, &closing]
        .iter()
        .any(|range| !file.comments_between(range.start, range.end).is_empty());
    if has_comments {
        opening = start..start + 1;
        closing = end - 1..end;
    }
    let follows_keyword = file
        .part(..start)
        .ends_with(|last: char| last.is_alphanumeric());
    let precedes_body = file
        .part(end..)
        .starts_with(|next: char| next.is_alphanumeric() || next == '{');
    report.edit(position, opening, if follows_keyword { " " } else { "" });
    report.edit(position, closing, if precedes_body { " " } else { "" });
}

fn as_and<'a>(file: &File<'_>, expression: ExprSyntax<'a>) -> Option<InfixOperatorExprSyntax<'a>> {
    expression
        .as_::<InfixOperatorExprSyntax<'_>>()
        .filter(|infix| file.text(*infix.operator()) == "&&")
}

fn in_parentheses(expression: ExprSyntax<'_>) -> Option<ExprSyntax<'_>> {
    let element = expression.as_::<TupleExprSyntax<'_>>()?.elements().only()?;
    Some(element.expression())
}

fn has_trailing_closure(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<FunctionCallExprSyntax<'_>>()
        .is_some_and(|call| call.trailing_closure().is_some())
}

fn contains_trailing_closure(node: Syntax<'_>) -> bool {
    node.as_().is_some_and(has_trailing_closure) || node.children().any(contains_trailing_closure)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed("prefer_condition_list", "if a /* why */ && b {}"),
            "if a /* why */ && b {}"
        );
    }

    #[test]
    fn keeps_keywords_apart() {
        assert_eq!(
            fixed("prefer_condition_list", "if(a && b) {}"),
            "if a, b {}"
        );
        assert_eq!(
            fixed("prefer_condition_list", "guard (a && b)else { }"),
            "guard a, b else { }"
        );
    }

    #[test]
    fn wraps_calls_that_end_with_a_closure() {
        assert_eq!(
            fixed("prefer_condition_list", "if a && b && f { } {}"),
            "if a, b, (f { }) {}"
        );
    }

    #[test]
    fn keeps_code_of_a_file_that_redeclares_the_operator() {
        let source = "func && (a: F, b: F) -> F { a }\nif a && b {}";
        assert_eq!(
            crate::lint::testing::fixed("prefer_condition_list", source),
            source
        );
    }
}
