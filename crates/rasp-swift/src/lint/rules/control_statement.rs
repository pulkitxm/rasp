use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CatchClauseSyntax, ConditionElementListSyntax, ExprSyntax, ExpressionPatternSyntax,
    FunctionCallExprSyntax, GuardStmtSyntax, IfExprSyntax, Keyword, LabeledExprSyntax,
    SequenceExprSyntax, SwitchExprSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenKind,
    TokenSyntax, TupleExprSyntax, WhileStmtSyntax,
};

pub const RULE: Rule = Rule::warning("control_statement", check);

type Edit = (Range<usize>, &'static str);

const REASON: &str = "`if`, `for`, `guard`, `switch`, `while`, and `catch` statements shouldn't unnecessarily wrap their conditionals or arguments in parentheses";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for node in file.nodes::<IfExprSyntax<'_>>() {
        check_conditions(file, node.if_keyword(), node.conditions(), report);
    }
    for node in file.nodes::<GuardStmtSyntax<'_>>() {
        check_conditions(file, node.guard_keyword(), node.conditions(), report);
    }
    for node in file.nodes::<WhileStmtSyntax<'_>>() {
        check_conditions(file, node.while_keyword(), node.conditions(), report);
    }
    for node in file.nodes::<SwitchExprSyntax<'_>>() {
        let subject = std::iter::once(*node.subject());
        check_subjects(file, node.switch_keyword(), subject, report);
    }
    for node in file.nodes::<CatchClauseSyntax<'_>>() {
        let subjects = node.catch_items().iter().filter_map(|item| {
            let pattern = item.pattern()?.as_::<ExpressionPatternSyntax<'_>>()?;
            Some(*pattern.expression())
        });
        check_subjects(file, node.catch_keyword(), subjects, report);
    }
}

fn check_conditions<'a>(
    file: &File<'a>,
    keyword: TokenSyntax<'a>,
    conditions: ConditionElementListSyntax<'a>,
    report: &mut Report<'_, '_>,
) {
    let subjects = conditions.iter().map(|element| element.condition());
    check_subjects(file, keyword, subjects, report);
}

fn check_subjects<'a>(
    file: &File<'a>,
    keyword: TokenSyntax<'a>,
    subjects: impl Iterator<Item = Syntax<'a>>,
    report: &mut Report<'_, '_>,
) {
    let wrapped: Vec<_> = subjects.filter_map(wrapped).collect();
    if wrapped.is_empty() {
        return;
    }
    let position = keyword.start_position();
    report.at(position, REASON);
    for (tuple, element) in wrapped {
        for (range, text) in unwrapping(file, keyword, tuple, element) {
            report.edit(position, range, text);
        }
    }
}

fn wrapped(subject: Syntax<'_>) -> Option<(TupleExprSyntax<'_>, LabeledExprSyntax<'_>)> {
    let tuple = subject.as_::<TupleExprSyntax<'_>>()?;
    let element = tuple.elements().only()?;
    (!has_trailing_closure(element.expression())).then_some((tuple, element))
}

fn has_trailing_closure(expression: ExprSyntax<'_>) -> bool {
    if let Some(call) = expression.as_::<FunctionCallExprSyntax<'_>>() {
        return call.trailing_closure().is_some()
            || call.called_expression().kind() == SyntaxKind::ClosureExpr;
    }
    expression
        .as_::<SequenceExprSyntax<'_>>()
        .is_some_and(|sequence| sequence.elements().iter().any(has_trailing_closure))
}

fn unwrapping<'a>(
    file: &File<'a>,
    keyword: TokenSyntax<'a>,
    tuple: TupleExprSyntax<'a>,
    element: LabeledExprSyntax<'a>,
) -> Vec<Edit> {
    let expression = element.expression();
    let mut edits = opening(keyword, tuple, expression);
    edits.push(closing(file, keyword, tuple, expression));
    let is_lossy = edits
        .iter()
        .any(|(range, _)| !file.comments_between(range.start, range.end).is_empty());
    if is_lossy || element.label().is_some() || has_unprotected_brace(*expression) {
        return Vec::new();
    }
    edits
}

fn opening(
    keyword: TokenSyntax<'_>,
    tuple: TupleExprSyntax<'_>,
    expression: ExprSyntax<'_>,
) -> Vec<Edit> {
    let parenthesis = tuple.start_position()..expression.start_position();
    if tuple.position() != keyword.end_position() {
        return vec![(parenthesis, "")];
    }
    let start = keyword.end_position_before_trailing_trivia();
    if keyword.is_keyword(Keyword::Switch) {
        return vec![(start..expression.position(), " ")];
    }
    vec![(start..tuple.position(), " "), (parenthesis, "")]
}

fn closing(
    file: &File<'_>,
    keyword: TokenSyntax<'_>,
    tuple: TupleExprSyntax<'_>,
    expression: ExprSyntax<'_>,
) -> Edit {
    let start = expression.end_position_before_trailing_trivia();
    let end = tuple.end_position_before_trailing_trivia();
    let next = tuple.next_token();
    if file.comments_between(end, tuple.end_position()).is_empty() {
        if keyword.is_keyword(Keyword::Switch) {
            return (start..tuple.end_position(), " ");
        }
        if next.is_some_and(|next| next.token_kind() == TokenKind::Comma) {
            return (start..tuple.end_position(), "");
        }
    }
    let is_glued = next.is_some_and(|next| {
        next.start_position() == end && next.token_kind() != TokenKind::LeftBrace
    });
    (start..end, if is_glued { " " } else { "" })
}

fn has_unprotected_brace(expression: Syntax<'_>) -> bool {
    let mut depth = 0_usize;
    expression.tokens().any(|token| {
        match token.token_kind() {
            TokenKind::LeftParen | TokenKind::LeftSquare => depth += 1,
            TokenKind::RightParen | TokenKind::RightSquare => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && token.token_kind() == TokenKind::LeftBrace
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn a_statement_has_one_finding_and_all_its_conditions_are_fixed() {
        let source = "if (a), let b, ( c ) {}\n";
        assert_eq!(positions("control_statement", "", source), [(1, Some(1))]);
        assert_eq!(
            fixed("control_statement", "", source),
            "if a, let b, c {}\n"
        );
    }

    #[test]
    fn words_next_to_the_parentheses_stay_apart() {
        let source = "guard(a)else { return }\ndo {} catch (b) where c {}\n";
        assert_eq!(
            fixed("control_statement", "", source),
            "guard a else { return }\ndo {} catch b where c {}\n"
        );
    }

    #[test]
    fn needed_parentheses_and_comments_stay() {
        let source = "if (a.b { c }.d) {}\nwhile (/* e */ f) {}\nswitch (g // h\n) {}\n";
        assert_eq!(
            positions("control_statement", "", source),
            [(1, Some(1)), (2, Some(1)), (3, Some(1))]
        );
        assert_eq!(fixed("control_statement", "", source), source);
    }
}
