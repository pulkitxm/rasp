use super::file::File;
use super::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, LabeledExprSyntax,
    MemberAccessExprSyntax, SyntaxCollection, SyntaxKind,
};

pub const REASON: &str =
    "Struct extension properties and methods are preferred over legacy functions";

#[derive(Clone, Copy)]
pub enum Replacement {
    Property(&'static str),
    Method(&'static str),
    Offset(&'static str),
}

impl Replacement {
    const fn argument_count(self) -> usize {
        match self {
            Self::Property(_) => 1,
            Self::Method(_) => 2,
            Self::Offset(_) => 3,
        }
    }
}

pub fn check(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    replacement: fn(&str) -> Option<Replacement>,
) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let found = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .and_then(|reference| replacement(reference.base_name().text()))
            .filter(|found| call.arguments().len() == found.argument_count());
        let Some(found) = found else {
            continue;
        };
        report.at(call.start_position(), REASON);
        fix(file, report, call, found);
    }
}

fn fix(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    call: FunctionCallExprSyntax<'_>,
    replacement: Replacement,
) {
    let arguments: Vec<_> = call.arguments().iter().collect();
    let Some(end) = replaceable_end(file, call, &arguments) else {
        return;
    };
    let start = call.start_position();
    let expressions: Vec<_> = arguments
        .iter()
        .map(|argument| argument.expression())
        .collect();
    let pieces = match (replacement, expressions.as_slice()) {
        (Replacement::Property(name), [receiver]) if has_explicit_base(*receiver) => {
            let (open, close) = parentheses(is_postfix(*receiver));
            vec![open.to_owned(), format!("{close}.{name}")]
        }
        (Replacement::Method(name), [receiver, argument])
            if has_explicit_base(*receiver) && has_explicit_base(*argument) =>
        {
            let (open, close) = parentheses(is_postfix(*receiver));
            vec![open.to_owned(), format!("{close}.{name}("), ")".to_owned()]
        }
        (Replacement::Offset(name), [receiver, ..]) if has_explicit_base(*receiver) => {
            let (open, close) = parentheses(is_postfix(*receiver));
            vec![
                open.to_owned(),
                format!("{close}.{name}(dx: "),
                ", dy: ".to_owned(),
                ")".to_owned(),
            ]
        }
        _ => return,
    };
    let starts = expressions
        .iter()
        .map(|expression| expression.start_position());
    let ends = expressions
        .iter()
        .map(|expression| expression.end_position_before_trailing_trivia());
    let gaps = std::iter::once(start)
        .chain(ends)
        .zip(starts.chain(std::iter::once(end)));
    for ((from, to), text) in gaps.zip(pieces) {
        report.edit(start, from..to, text);
    }
}

fn replaceable_end(
    file: &File<'_>,
    call: FunctionCallExprSyntax<'_>,
    arguments: &[LabeledExprSyntax<'_>],
) -> Option<usize> {
    let end = call.right_paren()?.end_position_before_trailing_trivia();
    let mut position = call.start_position();
    for argument in arguments {
        let expression = argument.expression();
        let has_comment = !file
            .comments_between(position, expression.start_position())
            .is_empty();
        if argument.label().is_some() || has_comment || expression.kind() == SyntaxKind::InOutExpr {
            return None;
        }
        position = expression.end_position_before_trailing_trivia();
    }
    let is_complete = call.trailing_closure().is_none();
    (is_complete && file.comments_between(position, end).is_empty()).then_some(end)
}

const fn parentheses(are_unneeded: bool) -> (&'static str, &'static str) {
    if are_unneeded { ("", "") } else { ("(", ")") }
}

fn has_explicit_base(expression: ExprSyntax<'_>) -> bool {
    let mut current = Some(expression);
    while let Some(expression) = current {
        current = if let Some(member) = expression.as_::<MemberAccessExprSyntax<'_>>() {
            if member.base().is_none() {
                return false;
            }
            member.base()
        } else {
            expression
                .as_::<FunctionCallExprSyntax<'_>>()
                .map(|call| call.called_expression())
        };
    }
    true
}

fn is_postfix(expression: ExprSyntax<'_>) -> bool {
    matches!(
        expression.kind(),
        SyntaxKind::DeclReferenceExpr
            | SyntaxKind::ForceUnwrapExpr
            | SyntaxKind::FunctionCallExpr
            | SyntaxKind::MemberAccessExpr
            | SyntaxKind::SubscriptCallExpr
            | SyntaxKind::TupleExpr
    )
}
