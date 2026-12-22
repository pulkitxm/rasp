use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, ForStmtSyntax, FunctionCallExprSyntax, LabeledExprSyntax, SwitchExprSyntax,
    Syntax, SyntaxCollection, SyntaxKind, TokenKind, trivia_text,
};

pub const RULE: Rule = Rule::warning("trailing_closure", check).opt_in();

const REASON: &str = "Trailing closure syntax should be used whenever possible";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let only_single = options.bool("only_single_muted_parameter", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some((argument, closure)) = last_closure(call, only_single) else {
            continue;
        };
        if is_in_condition(*call) {
            continue;
        }
        let position = closure.start_position();
        report.at(position, REASON);
        if !is_before_braces(*call) {
            move_out(file, call, argument, position, report);
        }
    }
}

fn last_closure(
    call: FunctionCallExprSyntax<'_>,
    only_single: bool,
) -> Option<(LabeledExprSyntax<'_>, ClosureExprSyntax<'_>)> {
    let arguments = call.arguments();
    let argument = arguments.last()?;
    let closure = argument.expression().as_::<ClosureExprSyntax<'_>>()?;
    let is_single = arguments.len() == 1 && argument.label().is_none();
    let follows_closure = argument
        .previous_sibling()
        .and_then(|before| before.as_::<LabeledExprSyntax<'_>>())
        .is_some_and(|before| before.expression().is::<ClosureExprSyntax<'_>>());
    (call.trailing_closure().is_none() && !follows_closure && (is_single || !only_single))
        .then_some((argument, closure))
}

fn is_in_condition(call: Syntax<'_>) -> bool {
    let mut child = call;
    call.ancestors().any(|parent| {
        let index = child.index_in_parent();
        child = parent;
        match parent.kind() {
            SyntaxKind::ConditionElement => true,
            SyntaxKind::ForStmt => index != ForStmtSyntax::BODY,
            _ => false,
        }
    })
}

fn is_before_braces(call: Syntax<'_>) -> bool {
    let is_followed_by_brace = call
        .last_token()
        .and_then(|token| token.next_token())
        .is_some_and(|next| next.token_kind() == TokenKind::LeftBrace);
    let mut child = call;
    is_followed_by_brace
        || call
            .ancestors()
            .take_while(|ancestor| {
                !matches!(
                    ancestor.kind(),
                    SyntaxKind::ClosureExpr | SyntaxKind::CodeBlock | SyntaxKind::SwitchCase
                )
            })
            .any(|parent| {
                let index = child.index_in_parent();
                child = parent;
                match parent.kind() {
                    SyntaxKind::CatchItem => true,
                    SyntaxKind::SwitchExpr => index == SwitchExprSyntax::SUBJECT,
                    _ => false,
                }
            })
}

fn move_out(
    file: &File<'_>,
    call: FunctionCallExprSyntax<'_>,
    argument: LabeledExprSyntax<'_>,
    position: usize,
    report: &mut Report<'_, '_>,
) {
    let Some((left, right)) = call.left_paren().zip(call.right_paren()) else {
        return;
    };
    let before = argument
        .previous_sibling()
        .and_then(|before| before.as_::<LabeledExprSyntax<'_>>());
    let start = match before {
        Some(before) => before.expression().end_position(),
        None => call
            .called_expression()
            .end_position_before_trailing_trivia(),
    };
    let is_followed_by_code = right.trailing_trivia().is_empty()
        && right
            .next_token()
            .is_some_and(|next| next.leading_trivia().is_empty());
    let closure_end = if is_followed_by_code {
        argument.expression().end_position()
    } else {
        argument.expression().end_position_before_trailing_trivia()
    };
    let end = right.end_position_before_trailing_trivia();
    if !file.comments_between(start, position).is_empty()
        || !file.comments_between(closure_end, end).is_empty()
    {
        return;
    }
    let comma = before.and_then(LabeledExprSyntax::trailing_comma);
    let mut text = match comma {
        Some(_) => format!("{})", trivia_text(right.leading_trivia())),
        None => String::new(),
    };
    let blanks_before = [
        comma.map_or_else(|| left.trailing_trivia(), |comma| comma.trailing_trivia()),
        argument.leading_trivia(),
    ]
    .concat();
    text.extend(
        trivia_text(&blanks_before)
            .chars()
            .filter(|character| matches!(character, ' ' | '\t')),
    );
    if !text.ends_with(' ') {
        text.push(' ');
    }
    report.edit(position, start..position, text);
    report.edit(position, closure_end..end, "");
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "trailing_closure";

    #[test]
    fn what_follows_the_call_stays() {
        assert_eq!(
            fixed(RULE, "a = b({ c } ) ? d(e, f: { g }) : h // i"),
            "a = b { c } ? d(e) { g } : h // i"
        );
    }

    #[test]
    fn nested_calls_are_changed_together() {
        assert_eq!(
            fixed(RULE, "a(\n  b: {\n    c(d, { e })\n  }\n)\n"),
            "a  {\n    c(d) { e }\n  }\n"
        );
    }

    #[test]
    fn a_brace_after_the_call_or_a_comment_prevents_the_change() {
        for source in [
            "switch a({ b }) { default: c }",
            "do {} catch a({ b }) {}",
            "let a = b({ c }) { didSet { d() } }",
            "a(b, /* c */ d: { e })",
        ] {
            assert_eq!(positions(RULE, source).len(), 1, "{source}");
            assert_eq!(fixed(RULE, source), source);
        }
    }

    #[test]
    fn everything_in_a_condition_is_free() {
        let source = "if a({ if b { c({ d }) } }) { e({ f }) }";
        assert_eq!(positions(RULE, source), [(1, 33)]);
    }

    #[test]
    fn only_a_single_argument_without_a_label_can_be_wanted() {
        let options = "{only_single_muted_parameter: true}";
        let source = "a({ b })\nc(d: { e })\nf(g, { h })";
        assert_eq!(positions_with(RULE, options, source), [(1, 3)]);
    }
}
