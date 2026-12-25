use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExprSyntax, FunctionCallExprSyntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("empty_parentheses_with_trailing_closure", check);

const REASON: &str =
    "When using trailing closures, empty parentheses should be avoided after the method call";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let (Some(left), Some(right), Some(closure)) = (
            call.left_paren(),
            call.right_paren(),
            call.trailing_closure(),
        ) else {
            continue;
        };
        if !call.arguments().is_empty() {
            continue;
        }
        let start = left.start_position();
        report.at(start, REASON);
        if !can_drop_parentheses(call.called_expression()) {
            continue;
        }
        let end = right.end_position_before_trailing_trivia();
        let closure_start = closure.start_position();
        if file.comments_between(start, closure_start).is_empty() {
            report.edit(start, start..closure_start, " ");
        } else if file.comments_between(start, end).is_empty()
            && closure.leading_trivia().is_empty()
        {
            report.edit(start, start..end, "");
        }
    }
}

fn can_drop_parentheses(called: ExprSyntax<'_>) -> bool {
    matches!(
        called.kind(),
        SyntaxKind::DeclReferenceExpr
            | SyntaxKind::ForceUnwrapExpr
            | SyntaxKind::GenericSpecializationExpr
            | SyntaxKind::MemberAccessExpr
            | SyntaxKind::OptionalChainingExpr
            | SyntaxKind::TupleExpr
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "empty_parentheses_with_trailing_closure";

    #[test]
    fn leaves_one_space_or_the_comment() {
        for (source, expected) in [
            ("f(){ 1 }", "f { 1 }"),
            ("f()\n{ 1 }", "f { 1 }"),
            ("f(/* a */) { 1 }", "f(/* a */) { 1 }"),
            ("f() /* a */ { 1 }", "f /* a */ { 1 }"),
            ("f() // a\n{ 1 }", "f() // a\n{ 1 }"),
        ] {
            assert_eq!(positions(RULE, "", source), [(1, Some(2))]);
            assert_eq!(fixed(RULE, "", source), expected);
        }
    }

    #[test]
    fn keeps_parentheses_that_separate_a_call() {
        for source in ["a[1]() { 2 }", "[Int]() { 2 }", "f { 1 }() { 2 }"] {
            assert_eq!(positions(RULE, "", source).len(), 1);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }
}
