use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, ExpressionPatternSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, SwitchCaseItemSyntax, Syntax, SyntaxCollection, SyntaxKind,
    TupleExprSyntax,
};

pub const RULE: Rule = Rule::warning("optional_enum_case_matching", check).opt_in();

const REASON: &str = "Matching an enum case against an optional enum without '?' is supported on Swift 5.1 and above";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for item in file.nodes::<SwitchCaseItemSyntax<'_>>() {
        let Some(pattern) = item.pattern().as_::<ExpressionPatternSyntax<'_>>() else {
            continue;
        };
        let expression = pattern.expression();
        match expression.as_::<TupleExprSyntax<'_>>() {
            Some(tuple) => {
                for element in tuple.elements().iter() {
                    check_optional(file, element.expression(), true, report);
                }
            }
            None => check_optional(file, expression, item.where_clause().is_some(), report),
        }
    }
}

fn check_optional(
    file: &File<'_>,
    expression: ExprSyntax<'_>,
    keeps_blanks: bool,
    report: &mut Report<'_, '_>,
) {
    let Some(optional) = expression.as_::<OptionalChainingExprSyntax<'_>>() else {
        return;
    };
    if matches!(
        optional.expression().kind(),
        SyntaxKind::BooleanLiteralExpr
            | SyntaxKind::DiscardAssignmentExpr
            | SyntaxKind::PatternExpr
    ) {
        return;
    }
    let mark = optional.question_mark();
    if names_a_case_of_optional(*optional.expression()) {
        report.at(mark.start_position(), REASON);
        return;
    }
    let start = mark.start_position();
    report.at(start, REASON);
    let end = mark.end_position();
    if keeps_blanks || !file.comments_between(start, end).is_empty() {
        report.edit(start, start..start + 1, "");
    } else {
        report.edit(start, start..end, "");
    }
}

fn names_a_case_of_optional(mut matched: Syntax<'_>) -> bool {
    if let Some(call) = matched.as_::<FunctionCallExprSyntax<'_>>() {
        matched = *call.called_expression();
    }
    matched
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|member| {
            matches!(
                member.decl_name().base_name().text().trim_matches('`'),
                "none" | "some"
            )
        })
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn ignores_patterns_that_need_the_question_mark() {
        assert_marked(
            "optional_enum_case_matching",
            "",
            "switch a {\ncase let b?: 1\ncase _?: 1\ncase true?: 1\ncase .c↓?: 1\ndefault: 1\n}",
        );
    }

    #[test]
    fn keeps_a_condition_on_its_own_line() {
        assert_eq!(
            fixed(
                "optional_enum_case_matching",
                "switch a {\ncase (.b?, 1)\n  where c: 1\ndefault: 1\n}"
            ),
            "switch a {\ncase (.b, 1)\n  where c: 1\ndefault: 1\n}"
        );
    }

    #[test]
    fn keeps_the_cases_that_optional_has_too() {
        let source = "switch k { case .none?: break; case .some?: break }";
        assert_eq!(fixed("optional_enum_case_matching", source), source);
        assert_eq!(
            fixed(
                "optional_enum_case_matching",
                "switch k { case .a?: break }"
            ),
            "switch k { case .a: break }"
        );
    }
}
