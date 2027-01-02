use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::TriviaPiece;

pub const RULE: Rule = Rule::warning("vertical_whitespace", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let limit = options.usize("max_empty_lines").unwrap_or(1);
    for token in &file.tokens {
        let mut position = token.position();
        let mut gap = Gap::new(position == 0);
        for piece in token.leading_trivia() {
            let end = position + piece.byte_len();
            match newlines(*piece) {
                Some(count) => gap.push(position..end, count, limit),
                None if !piece.is_space_or_tab() => {
                    gap.close(file, limit, report);
                    gap = Gap::new(false);
                }
                None => {}
            }
            position = end;
        }
        gap.close(file, limit, report);
    }
}

const fn newlines(piece: TriviaPiece<'_>) -> Option<usize> {
    match piece {
        TriviaPiece::Newlines(count)
        | TriviaPiece::CarriageReturns(count)
        | TriviaPiece::CarriageReturnLineFeeds(count)
        | TriviaPiece::Formfeeds(count)
        | TriviaPiece::VerticalTabs(count) => Some(count),
        _ => None,
    }
}

struct Gap {
    is_at_start: bool,
    newlines: usize,
    allowed_end: Option<usize>,
    first_excess: Option<usize>,
    end: usize,
}

impl Gap {
    const fn new(is_at_start: bool) -> Self {
        Self {
            is_at_start,
            newlines: 0,
            allowed_end: None,
            first_excess: None,
            end: 0,
        }
    }

    fn push(&mut self, range: Range<usize>, count: usize, limit: usize) {
        let width = range.len().checked_div(count).unwrap_or(range.len());
        let newline = |index: usize| {
            (self.newlines <= index && index < self.newlines + count)
                .then(|| range.start + (index - self.newlines) * width)
        };
        let excess = newline(limit.saturating_add(1));
        let allowed = newline(limit).map(|position| position + width);
        self.first_excess = self.first_excess.or(excess);
        self.allowed_end = self.allowed_end.or(allowed);
        self.newlines += count;
        self.end = range.end;
    }

    fn close(&self, file: &File<'_>, limit: usize, report: &mut Report<'_, '_>) {
        let empty_lines = if self.is_at_start {
            self.newlines
        } else {
            self.newlines.saturating_sub(1)
        };
        let position = if self.is_at_start {
            self.allowed_end
        } else {
            self.first_excess
        };
        let Some(position) = position else {
            return;
        };
        if position == file.source.len() {
            report.line(1, reason(limit, empty_lines));
            return;
        }
        report.at(position, reason(limit, empty_lines));
        if empty_lines <= file.written.settings().maximum_blank_lines {
            report.accept_from_formatter(position, Layout::Always);
        }
        if let (Some(allowed_end), Some(_)) = (self.allowed_end, self.first_excess) {
            report.edit(position, allowed_end..self.end, "");
        }
    }
}

fn reason(limit: usize, empty_lines: usize) -> String {
    let allowed = if limit == 1 {
        "a single empty line".to_owned()
    } else {
        format!("maximum {limit} empty lines")
    };
    format!("Limit vertical whitespace to {allowed}; currently {empty_lines}")
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{findings, fixed, positions};

    #[test]
    fn empty_lines_at_the_start_are_all_counted() {
        let source = "\n  \n\nlet a\n";
        assert_eq!(
            findings("vertical_whitespace", "", source)[0].3,
            "Limit vertical whitespace to a single empty line; currently 3"
        );
        assert_eq!(fixed("vertical_whitespace", "", source), "\n  \nlet a\n");
    }

    #[test]
    fn a_file_of_two_empty_lines_is_reported_as_a_whole() {
        for source in ["\n\n", "   \n\n"] {
            assert_eq!(
                positions("vertical_whitespace", "", source),
                [(1, None)],
                "{source:?}"
            );
            assert_eq!(fixed("vertical_whitespace", "", source), source);
        }
    }

    #[test]
    fn a_comment_separates_empty_lines() {
        let options = "vertical_whitespace: {max_empty_lines: 2}";
        let source = "a\n\n\n// b\n\n\n\n/*\n\n\n\n*/\n\n\nc\n";
        assert_eq!(
            positions("vertical_whitespace", options, source),
            [(7, Some(1))]
        );
        assert_eq!(
            fixed("vertical_whitespace", options, source),
            "a\n\n\n// b\n\n\n/*\n\n\n\n*/\n\n\nc\n"
        );
    }
}
