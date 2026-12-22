use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, TriviaPiece};

pub const RULE: Rule = Rule::warning("vertical_whitespace_closing_braces", check).opt_in();

const REASON: &str = "Don't include vertical whitespace (empty line) before closing braces";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let needs_trivial_line = options.bool("only_enforce_before_trivial_lines", false);
    let mut start = 0;
    for token in &file.tokens {
        let end = token.start_position();
        let mut follows_line_comment = false;
        for comment in file.comments_between(start, end) {
            if needs_trivial_line && !follows_line_comment {
                report_lines(repeated_blank_lines(file, start..comment.start), report);
            }
            start = comment.end();
            follows_line_comment = matches!(
                comment.piece,
                TriviaPiece::LineComment(_) | TriviaPiece::DocLineComment(_)
            );
        }
        let gap = start..end;
        start = token.end_position_before_trailing_trivia();
        if follows_line_comment {
            continue;
        }
        let ends_block = match token.token_kind() {
            TokenKind::RightBrace | TokenKind::RightParen | TokenKind::RightSquare => {
                !needs_trivial_line || is_trivial(file, end)
            }
            TokenKind::EndOfFile => needs_trivial_line,
            _ => false,
        };
        if ends_block {
            report_lines(blank_lines(file, gap), report);
        } else if needs_trivial_line {
            report_lines(repeated_blank_lines(file, gap), report);
        }
    }
}

fn report_lines(lines: Option<Range<usize>>, report: &mut Report<'_, '_>) {
    if let Some(lines) = lines {
        report.at(lines.start, REASON);
        report.edit(lines.start, lines, "");
    }
}

fn blank_lines(file: &File<'_>, gap: Range<usize>) -> Option<Range<usize>> {
    let text = &file.source[gap.clone()];
    let (first, last) = (text.find('\n')?, text.rfind('\n')?);
    (first < last).then(|| gap.start + first + 1..gap.start + last + 1)
}

fn repeated_blank_lines(file: &File<'_>, gap: Range<usize>) -> Option<Range<usize>> {
    let last = file.source[gap.clone()].rfind('\n')?;
    blank_lines(file, gap.start..gap.start + last)
}

fn is_trivial(file: &File<'_>, position: usize) -> bool {
    let line = file.source.get(position..).unwrap_or_default();
    line.trim_start_matches([' ', '\t', ')', ']', '}'])
        .chars()
        .next()
        .is_none_or(|next| matches!(next, '\n' | '\r'))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, fixed_with, positions, positions_with};

    const RULE: &str = "vertical_whitespace_closing_braces";

    #[test]
    fn blank_lines_after_a_block_comment_are_removed() {
        assert_eq!(
            fixed(RULE, "a {\n  b // b\n\n  /* c */\n\n \n  }\n"),
            "a {\n  b // b\n\n  /* c */\n  }\n"
        );
    }

    #[test]
    fn a_blank_line_after_a_line_comment_is_allowed() {
        for comment in ["// b", "/// b", "/* b */ // c", "\n  // b"] {
            let source = format!("a {{\n  a {comment}\n\n}}\n");
            assert_eq!(positions(RULE, &source), [], "{source}");
        }
    }

    #[test]
    fn a_line_with_more_than_brackets_can_be_ignored() {
        let source = "a([\n\n  ].b(c {\n\n  }))\n";
        assert_eq!(positions(RULE, source), [(2, 1), (4, 1)]);
        let options = "{only_enforce_before_trivial_lines: true}";
        assert_eq!(positions_with(RULE, options, source), [(4, 1)]);
    }

    #[test]
    fn a_line_with_nothing_is_trivial_too() {
        let options = "{only_enforce_before_trivial_lines: true}";
        let source = "a\n\nb\n\n\n \nc // d\n\n\n/* e */\n\n\nf\n\n";
        assert_eq!(positions(RULE, source), []);
        assert_eq!(
            positions_with(RULE, options, source),
            [(4, 1), (11, 1), (14, 1)]
        );
        assert_eq!(
            fixed_with(RULE, options, source),
            "a\n\nb\n \nc // d\n\n\n/* e */\n\nf\n"
        );
    }
}
