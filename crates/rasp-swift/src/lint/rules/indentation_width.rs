use std::collections::BTreeSet;

use super::Rule;
use crate::lint::file::{File, Line};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ConditionElementListSyntax, StringLiteralExprSyntax, Syntax, TokenKind};

pub const RULE: Rule = Rule::warning("indentation_width", check).opt_in();

const FIRST_LINE: &str = "The first line shall not be indented";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let width = options
        .usize("indentation_width")
        .filter(|width| *width > 0)
        .unwrap_or(4);
    let ignored = ignored_lines(file, options);
    let mut previous: Vec<usize> = Vec::new();
    for line in &file.lines {
        let indentation = file.indentation(line.start);
        if line.text.trim_ascii().is_empty() || ignored.contains(&line.number) {
            continue;
        }
        let tabs = indentation.matches('\t').count();
        let spaces = indentation.len() - tabs;
        if tabs > 0 && spaces > 0 {
            report.at(
                line.start,
                format!(
                    "Code should be indented with tabs or {width} spaces, but not both in the \
                     same line"
                ),
            );
        }
        let columns = spaces + tabs * width;
        let Some((last_valid, last)) = previous.first().zip(previous.last()) else {
            if columns > 0 {
                report.at(line.start, FIRST_LINE);
            }
            previous.push(columns);
            continue;
        };
        let continues_last_valid = is_step(*last_valid, columns, width);
        if !previous.iter().any(|from| is_step(*from, columns, width)) {
            report.at(line.start, reason(columns >= *last, width));
        }
        if continues_last_valid {
            previous.clear();
        }
        previous.push(columns);
    }
}

const fn is_step(from: usize, to: usize, width: usize) -> bool {
    to == from + width || to <= from && (from - to).is_multiple_of(width)
}

fn reason(is_deeper: bool, width: usize) -> String {
    if is_deeper {
        format!("Code should be indented using one tab or {width} spaces")
    } else {
        format!("Code should be unindented by multiples of one tab or multiples of {width} spaces")
    }
}

fn ignored_lines(file: &File<'_>, options: &Options) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    if !options.bool("include_comments", true) {
        lines.extend(comment_lines(file));
    }
    if !options.bool("include_compiler_directives", true) {
        lines.extend(directive_lines(file));
    }
    if !options.bool("include_multiline_strings", true) {
        for string in file.nodes::<StringLiteralExprSyntax<'_>>() {
            let (first, last) = line_span(file, *string);
            lines.extend(first + 1..last);
        }
    }
    if !options.bool("include_multiline_conditions", false) {
        for conditions in file.nodes::<ConditionElementListSyntax<'_>>() {
            let (first, last) = line_span(file, *conditions);
            lines.extend(first + 1..=last);
        }
    }
    lines
}

fn line_span(file: &File<'_>, node: Syntax<'_>) -> (usize, usize) {
    (
        file.line_number(node.start_position()),
        file.line_number(node.end_position_before_trailing_trivia()),
    )
}

fn comment_lines(file: &File<'_>) -> impl Iterator<Item = usize> {
    let mut code = BTreeSet::new();
    for token in &file.tokens {
        let (first, last) = line_span(file, **token);
        if token.token_kind() != TokenKind::EndOfFile {
            code.extend(first..=last);
        }
    }
    file.lines
        .iter()
        .map(|line| line.number)
        .filter(move |number| !code.contains(number))
}

fn directive_lines(file: &File<'_>) -> impl Iterator<Item = usize> {
    file.tokens.iter().filter_map(|token| {
        let line: &Line<'_> = file
            .lines
            .get(file.line_number(token.start_position()) - 1)?;
        let is_directive = matches!(
            token.token_kind(),
            TokenKind::PoundElse
                | TokenKind::PoundElseif
                | TokenKind::PoundEndif
                | TokenKind::PoundIf
        );
        let is_first = line.start + file.indentation(line.start).len() == token.start_position();
        (is_directive && is_first).then_some(line.number)
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with, violations};

    const RULE: &str = "indentation_width";

    #[test]
    fn a_wrong_line_is_reported_once() {
        let source = "a {\n   b\n   c\n    d\n        e\n}\n";
        assert_eq!(positions(RULE, source), [(2, 1)]);
        assert_eq!(positions(RULE, "a {\n\t\tb\n\t\tc\n}"), [(2, 1)]);
    }

    #[test]
    fn every_problem_has_its_reason() {
        let reasons: Vec<_> = violations(
            RULE,
            "{indentation_width: 2}",
            " a\n   b\n\t c\nd {\n  e\n f\n}\n",
        )
        .into_iter()
        .map(|violation| violation.reason)
        .collect();
        assert_eq!(
            reasons,
            [
                "The first line shall not be indented",
                "Code should be indented with tabs or 2 spaces, but not both in the same line",
                "Code should be unindented by multiples of one tab or multiples of 2 spaces",
                "Code should be unindented by multiples of one tab or multiples of 2 spaces",
            ]
        );
    }

    #[test]
    fn some_lines_can_be_left_out() {
        let source =
            "a {\n  // b\n  #if c\n    d\n  #endif\n    e(\"\"\"\n      f\n    \"\"\")\n}\n";
        assert_eq!(positions(RULE, source), [(2, 1), (5, 1), (7, 1)]);
        let options = "{include_comments: false, include_compiler_directives: false, \
                       include_multiline_strings: false}";
        assert_eq!(positions_with(RULE, options, source), []);
    }

    #[test]
    fn conditions_can_be_aligned() {
        let source = "if a,\n   b {\n    c\n}\n";
        assert_eq!(positions(RULE, source), []);
        let options = "{include_multiline_conditions: true}";
        assert_eq!(positions_with(RULE, options, source), [(2, 1)]);
    }
}
