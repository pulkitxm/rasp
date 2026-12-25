use super::Rule;
use crate::lint::declarations::declares_function;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DiscardAssignmentExprSyntax, ExprSyntax, ExpressionPatternSyntax, FunctionCallExprSyntax,
    MatchingPatternConditionSyntax, MemberAccessExprSyntax, PatternSyntax, SwitchCaseItemSyntax,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("empty_enum_arguments", check);

const REASON: &str =
    "Arguments can be omitted when matching enums with associated values if they are not used";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let items = file
        .nodes::<SwitchCaseItemSyntax<'_>>()
        .map(|item| item.pattern());
    let conditions = file
        .nodes::<MatchingPatternConditionSyntax<'_>>()
        .map(|condition| condition.pattern());
    for pattern in items.chain(conditions) {
        check_pattern(file, pattern, report);
    }
}

fn check_pattern<'a>(file: &File<'a>, pattern: PatternSyntax<'a>, report: &mut Report<'_, '_>) {
    let Some(call) = pattern
        .as_::<ExpressionPatternSyntax<'_>>()
        .and_then(|pattern| pattern.expression().as_::<FunctionCallExprSyntax<'_>>())
        .filter(|call| is_implicit_member(*call) && has_empty_arguments(*call))
    else {
        return;
    };
    let calls = innermost_calls(call);
    let Some(parenthesis) = calls.first().and_then(|call| call.left_paren()) else {
        return;
    };
    let position = parenthesis.start_position();
    report.at(position, REASON);
    for call in calls {
        let start = call
            .called_expression()
            .end_position_before_trailing_trivia();
        let end = call.end_position_before_trailing_trivia();
        if file.comments_between(start, end).is_empty() && !declares_function(file, "~=") {
            report.edit(position, start..end, "");
        }
    }
}

fn is_implicit_member(call: FunctionCallExprSyntax<'_>) -> bool {
    call.called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|member| member.base().is_none())
}

fn has_empty_arguments(call: FunctionCallExprSyntax<'_>) -> bool {
    call.called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|member| member.decl_name().base_name().text() != "init")
        && call
            .arguments()
            .iter()
            .all(|argument| is_unused(argument.expression()))
}

fn is_unused(expression: ExprSyntax<'_>) -> bool {
    expression.is::<DiscardAssignmentExprSyntax<'_>>()
        || expression
            .as_::<FunctionCallExprSyntax<'_>>()
            .is_some_and(has_empty_arguments)
}

fn innermost_calls(call: FunctionCallExprSyntax<'_>) -> Vec<FunctionCallExprSyntax<'_>> {
    let calls: Vec<_> = call
        .arguments()
        .iter()
        .filter_map(|argument| argument.expression().as_::<FunctionCallExprSyntax<'_>>())
        .flat_map(innermost_calls)
        .collect();
    if calls.is_empty() { vec![call] } else { calls }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "empty_enum_arguments";

    #[test]
    fn repairs_every_innermost_case() {
        let source = "if case .a(.b(_), .c (_, _), _) = x {}";
        assert_eq!(positions(RULE, "", source), [(1, Some(14))]);
        assert_eq!(fixed(RULE, "", source), "if case .a(.b, .c, _) = x {}");
    }

    #[test]
    fn only_the_outer_case_has_to_leave_out_its_type() {
        let source = "if case .a(B.c(_)) = x {}\nif case A.a(B.c(_)) = x {}";
        assert_eq!(positions(RULE, "", source), [(1, Some(15))]);
        assert_eq!(
            fixed(RULE, "", source),
            "if case .a(B.c) = x {}\nif case A.a(B.c(_)) = x {}"
        );
    }

    #[test]
    fn keeps_comments_and_functions() {
        for source in ["if case .a(_ /* b */) = x {}", "if case A.a() = x {}"] {
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn keeps_code_of_a_file_that_redeclares_the_operator() {
        let source = "func ~= (a: V, b: E) -> Bool { true }\nswitch e { case .even(): break }";
        assert_eq!(
            crate::lint::testing::fixed("empty_enum_arguments", source),
            source
        );
    }
}
