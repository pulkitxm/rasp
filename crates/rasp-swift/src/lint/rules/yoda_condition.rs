use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{InfixOperatorExprSyntax, Syntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("yoda_condition", check).opt_in();

const REASON: &str =
    "The constant literal should be placed on the right-hand side of the comparison operator";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        if matches!(
            file.text(*comparison.operator()),
            "==" | "!=" | "<" | ">" | "<=" | ">="
        ) && is_literal(*comparison.left_operand())
            && !is_literal(*comparison.right_operand())
            && is_in_condition(*comparison)
        {
            report.at(comparison.start_position(), REASON);
        }
    }
}

fn is_literal(expression: Syntax<'_>) -> bool {
    matches!(
        expression.kind(),
        SyntaxKind::BooleanLiteralExpr
            | SyntaxKind::FloatLiteralExpr
            | SyntaxKind::IntegerLiteralExpr
            | SyntaxKind::NilLiteralExpr
            | SyntaxKind::StringLiteralExpr
    )
}

fn is_in_condition(comparison: Syntax<'_>) -> bool {
    comparison
        .ancestors_or_self()
        .find(|node| {
            node.parent().is_none_or(|parent| {
                parent.kind() != SyntaxKind::InfixOperatorExpr
                    && (parent.kind() != SyntaxKind::TernaryExpr || node.index_in_parent() != 0)
            })
        })
        .and_then(Syntax::parent)
        .is_some_and(|parent| {
            matches!(
                parent.kind(),
                SyntaxKind::ConditionElement | SyntaxKind::RepeatStmt
            )
        })
}
