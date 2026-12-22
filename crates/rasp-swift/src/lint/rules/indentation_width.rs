use std::collections::{BTreeMap, BTreeSet};

use super::Rule;
use crate::lint::file::{File, Line};
use crate::lint::kinds::{Kind, KindRange, kind_ranges};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ConditionElementListSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("indentation_width", check).opt_in();

const FIRST_LINE: &str = "The first line shall not be indented";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let width = options
        .usize("indentation_width")
        .filter(|width| *width > 0)
        .unwrap_or(4);
    let ignored = ignored_lines(file, options);
    let conditions = condition_columns(file);
    let checks_conditions = options.bool("include_multiline_conditions", false);
    let mut previous: Vec<usize> = Vec::new();
    for line in &file.lines {
        let indentation = file.indentation(line.start);
        if line.text.trim_ascii().is_empty() || ignored.contains(&line.number) {
            continue;
        }
        let tabs = indentation.matches('\t').count();
        let spaces = indentation.len() - tabs;
        let columns = spaces + tabs * width;
        if let Some(expected) = conditions.get(&line.number) {
            if checks_conditions && columns != *expected {
                report.at(
                    line.start,
                    format!(
                        "Multi-line condition should be aligned with the first condition \
                         (expected {expected} spaces, got {columns})"
                    ),
                );
            }
            continue;
        }
        if tabs > 0 && spaces > 0 {
            report.at(
                line.start,
                format!(
                    "Code should be indented with tabs or {width} spaces, but not both in the \
                     same line"
                ),
            );
        }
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
    let skips = |option: &str| !options.bool(option, true);
    let (comments, directives, strings) = (
        skips("include_comments"),
        skips("include_compiler_directives"),
        skips("include_multiline_strings"),
    );
    if !(comments || directives || strings) {
        return BTreeSet::new();
    }
    let ranges = kind_ranges(file);
    let is_ignored = |line: &Line<'_>| {
        let end = line.start + line.text.len();
        let first = ranges.partition_point(|range| range.end <= line.start);
        let after = ranges.partition_point(|range| range.start < end);
        let Some([first, rest @ ..]) = ranges.get(first..after) else {
            return false;
        };
        let is_comment = |range: &KindRange| matches!(range.kind, Kind::Comment | Kind::DocComment);
        directives && first.kind == Kind::PoundDirective
            || comments && is_comment(first) && rest.iter().all(is_comment)
            || strings
                && first.kind == Kind::String
                && first.start < line.start
                && (!rest.is_empty() || end < first.end)
    };
    file.lines
        .iter()
        .filter(|line| is_ignored(line))
        .map(|line| line.number)
        .collect()
}

fn condition_columns(file: &File<'_>) -> BTreeMap<usize, usize> {
    let mut columns = BTreeMap::new();
    for conditions in file.nodes::<ConditionElementListSyntax<'_>>() {
        let Some(statement) = conditions.parent().filter(|_| conditions.len() > 1) else {
            continue;
        };
        let start = conditions.start_position();
        let column = start - file.line_start(start);
        let keyword_line = file.line_number(statement.start_position());
        let last = file.line_number(conditions.end_position_before_trailing_trivia());
        for line in keyword_line + 1..=last {
            _ = columns.entry(line).or_insert(column);
        }
    }
    columns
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
    fn the_lines_of_a_condition_are_left_out_from_the_keyword_on() {
        let source = "guard\n   a,\n     b\nelse { c }\n";
        assert_eq!(positions(RULE, source), []);
        assert_eq!(positions(RULE, "guard\n   a\nelse { c }\n"), [(2, 1)]);
        assert_eq!(positions(RULE, "if d(\n   a) { }\n"), [(2, 1)]);
    }

    #[test]
    fn the_lines_of_a_condition_can_be_aligned() {
        let source = "if a,\n   b,\n  c {\n    d\n}\n";
        let options = "{include_multiline_conditions: true}";
        let found = violations(RULE, options, source);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].location.line, found[0].location.character),
            (3, Some(1))
        );
        assert_eq!(
            found[0].reason,
            "Multi-line condition should be aligned with the first condition (expected 3 spaces, \
             got 2)"
        );
    }

    #[test]
    fn only_the_tokens_with_a_kind_count() {
        let options = "{include_comments: false, include_multiline_strings: false}";
        let ignored = "a {\n  } // b\n";
        assert_eq!(positions(RULE, ignored), [(2, 1)]);
        assert_eq!(positions_with(RULE, options, ignored), []);
        let string = "a(\"\"\"\n    b\n  \"\"\", c: [\n    1\n  ])\n";
        assert_eq!(positions_with(RULE, options, string), [(5, 1)]);
        let end = "a(\"\"\"\n    b\n  \"\"\")\n";
        assert_eq!(positions_with(RULE, options, end), [(3, 1)]);
        let code = "a(\"\"\"\n   \\(\n     b)\n   \"\"\")\n";
        assert_eq!(positions_with(RULE, options, code), [(3, 1), (4, 1)]);
    }
}
