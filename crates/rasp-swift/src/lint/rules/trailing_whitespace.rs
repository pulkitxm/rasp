use super::Rule;
use crate::lint::file::{File, Line};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::StringLiteralExprSyntax;

pub const RULE: Rule = Rule::warning("trailing_whitespace", check);

const REASON: &str = "Lines should not have trailing whitespace";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignores_empty_lines = options.bool("ignores_empty_lines", false);
    let ignores_comments = options.bool("ignores_comments", true);
    let ignores_literals = options.bool("ignores_literals", false);
    for line in &file.lines {
        let text = line.text.trim_end_matches([' ', '\t']);
        let end = line.start + text.len();
        if end == line.end()
            || (ignores_empty_lines && text.is_empty())
            || (ignores_comments && ends_in_comment(file, line, end))
            || (ignores_literals && ends_in_string(file, line))
        {
            continue;
        }
        report.at(end, REASON);
        report.edit(end, end..line.end(), "");
    }
}

fn ends_in_comment(file: &File<'_>, line: &Line<'_>, end: usize) -> bool {
    let indentation = line.text.len() - line.text.trim_start_matches([' ', '\t']).len();
    file.comments_between(0, line.end())
        .last()
        .is_some_and(|comment| {
            comment.end() >= end
                && comment.end() > line.start
                && (comment.text.starts_with("//") || comment.start <= line.start + indentation)
        })
}

fn ends_in_string(file: &File<'_>, line: &Line<'_>) -> bool {
    file.nodes::<StringLiteralExprSyntax<'_>>().any(|literal| {
        literal.start_position() < line.start
            && literal.end_position_before_trailing_trivia() > line.start
    })
}
