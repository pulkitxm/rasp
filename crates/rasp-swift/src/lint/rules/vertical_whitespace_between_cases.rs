use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::newlines;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::trivia::length_through;
use crate::syntax::{
    SwitchCaseListSyntax, SwitchCaseSyntax, Syntax, SyntaxNode, Trivia, TriviaPiece,
};

pub const RULE: Rule = Rule::warning("vertical_whitespace_between_cases", check).opt_in();

const REASON: &str = "Include a single empty line between switch cases";

struct Gap<'a> {
    start: usize,
    trivia: Trivia<'a>,
    comments: Option<(usize, usize)>,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let is_separated = options.choice("separation", &["always", "never"]) != Some("never");
    for list in file.nodes::<SwitchCaseListSyntax<'_>>() {
        let cases: Vec<_> = list.syntax().children().collect();
        for [previous, case] in cases.array_windows() {
            let gap = Gap::before(*case);
            if is_separated {
                check_blank_line(file, *previous, *case, &gap, report);
            } else {
                check_no_blank_line(case.start_position(), &gap, report);
            }
        }
    }
}

fn check_blank_line(
    file: &File<'_>,
    previous: Syntax<'_>,
    case: Syntax<'_>,
    gap: &Gap<'_>,
    report: &mut Report<'_, '_>,
) {
    let has_blank_line = gap.blanks().any(|(_, blanks)| newlines(blanks) > 1)
        || touches_blank_line(file, previous, case);
    if !has_blank_line && !are_short_neighbors(file, previous, case) {
        let position = case.start_position();
        report.at(position, REASON);
        let new_line = gap.new_line();
        report.edit(position, new_line..new_line, "\n");
    }
}

fn check_no_blank_line(position: usize, gap: &Gap<'_>, report: &mut Report<'_, '_>) {
    let blank_lines: Vec<_> = gap
        .blanks()
        .filter(|(_, blanks)| newlines(blanks) > 1)
        .filter_map(|(start, blanks)| {
            let last = blanks.iter().rposition(|piece| piece.is_newline())?;
            Some(start..start + length_through(blanks, last))
        })
        .collect();
    if !blank_lines.is_empty() {
        report.at(position, REASON);
    }
    for range in blank_lines {
        report.edit(position, range, "\n");
    }
}

fn touches_blank_line(file: &File<'_>, previous: Syntax<'_>, case: Syntax<'_>) -> bool {
    let line = file.line_number(case.start_position());
    line == file.line_number(previous.end_position_before_trailing_trivia())
        && [line.checked_sub(2), Some(line)]
            .into_iter()
            .flatten()
            .filter_map(|index| file.lines.get(index))
            .any(|line| line.text.trim().is_empty())
}

fn are_short_neighbors(file: &File<'_>, previous: Syntax<'_>, case: Syntax<'_>) -> bool {
    let line = file.line_number(case.start_position());
    line == file.line_number(previous.start_position()) + 1
        && [previous, case].iter().all(|case| {
            case.is::<SwitchCaseSyntax<'_>>()
                && file.line_number(case.start_position()) == file.line_number(case.end_position())
        })
}

impl<'a> Gap<'a> {
    fn before(case: Syntax<'a>) -> Self {
        let trivia = case.leading_trivia();
        let first = trivia.iter().position(|piece| piece.is_comment());
        let last = trivia.iter().rposition(|piece| piece.is_comment());
        Self {
            start: case.position(),
            trivia,
            comments: first.zip(last),
        }
    }

    fn blanks(&self) -> impl Iterator<Item = (usize, Trivia<'a>)> {
        let (before, after) = match self.comments {
            Some((first, last)) => {
                let (before, _) = self.trivia.split_at(first);
                let (_, after) = self.trivia.split_at(last + 1);
                (before, Some((self.position_after(last), after)))
            }
            None => (self.trivia, None),
        };
        std::iter::once((self.start, before)).chain(after)
    }

    fn new_line(&self) -> usize {
        match self.comments {
            Some((_, last)) if self.blank_before(last) != self.blank_before(self.trivia.len()) => {
                self.position_after(last)
            }
            _ => self.start,
        }
    }

    fn position_after(&self, index: usize) -> usize {
        self.start + length_through(self.trivia, index)
    }

    fn blank_before(&self, index: usize) -> Option<&'a TriviaPiece<'a>> {
        self.trivia
            .get(index.checked_sub(1)?)
            .filter(|piece| piece.is_space_or_tab())
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, fixed_with, positions, violations};

    const RULE: &str = "vertical_whitespace_between_cases";

    #[test]
    fn comments_belong_to_the_case_with_their_indentation() {
        assert_eq!(
            fixed(
                RULE,
                "switch a {\ncase b:\n  c\n  // c\ncase d:\n  e\n// f\ncase f:\n  g\n}\n"
            ),
            "switch a {\ncase b:\n  c\n  // c\n\ncase d:\n  e\n\n// f\ncase f:\n  g\n}\n"
        );
    }

    #[test]
    fn short_cases_need_no_blank_line_between_them() {
        let source = "switch a {\ncase b: c\ncase d: e\n// f\ncase f: g\ncase h:\n  i\n}\n";
        assert_eq!(positions(RULE, source), [(5, 1), (6, 1)]);
    }

    #[test]
    fn blank_lines_can_be_forbidden() {
        let options = "{separation: never}";
        let source = "switch a {\ncase b: c\n \n// d\n\n// e\n\ncase d: e\n}\n";
        assert_eq!(violations(RULE, options, source).len(), 1);
        assert_eq!(
            fixed_with(RULE, options, source),
            "switch a {\ncase b: c\n// d\n\n// e\ncase d: e\n}\n"
        );
    }

    #[test]
    fn a_blank_line_below_counts_for_every_case_on_a_line() {
        let source = "switch a { case b: c; default: e }\n \nf()\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn a_blank_line_above_counts_for_every_case_on_a_line() {
        let source = "\nswitch a { case b: c case d: e }";
        assert!(positions(RULE, source).is_empty());
        assert_eq!(positions(RULE, source.trim_start()), [(1, 22)]);
    }
}
