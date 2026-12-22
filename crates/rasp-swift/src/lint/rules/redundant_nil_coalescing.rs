use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{BinaryOperatorExprSyntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("redundant_nil_coalescing", check).opt_in();

const REASON: &str = "Coalescing operator with right-hand side nil is redundant";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for operator in file.nodes::<BinaryOperatorExprSyntax<'_>>() {
        let Some(nil) = operator.next_sibling().filter(|next| {
            next.kind() == SyntaxKind::NilLiteralExpr && next.next_sibling().is_none()
        }) else {
            continue;
        };
        if operator.operator().text() != "??" {
            continue;
        }
        let position = operator.start_position();
        report.at(position, REASON);
        let start = operator.previous_sibling().map_or(position, |value| {
            value.end_position_before_trailing_trivia()
        });
        let end = nil.end_position_before_trailing_trivia();
        if file.comments_between(start, end).is_empty() {
            report.edit(position, start..end, "");
        }
    }
}
