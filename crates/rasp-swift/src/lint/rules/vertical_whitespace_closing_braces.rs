use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::blank_lines;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, trivia_len};

pub const RULE: Rule = Rule::warning("vertical_whitespace_closing_braces", check).opt_in();

const REASON: &str = "Don't include vertical whitespace (empty line) before closing braces";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let needs_trivial_line = options.bool("only_enforce_before_trivial_lines", false);
    for token in &file.tokens {
        if !matches!(
            token.token_kind(),
            TokenKind::RightBrace | TokenKind::RightParen | TokenKind::RightSquare
        ) {
            continue;
        }
        let trivia = token.leading_trivia();
        let start = trivia
            .iter()
            .rposition(|piece| !piece.is_whitespace())
            .map_or(0, |last| last + 1);
        let position = token.position() + trivia_len(&trivia[..start]);
        if let Some(range) = blank_lines(&trivia[start..], position)
            && (!needs_trivial_line || is_trivial(file, token.start_position()))
        {
            report.at(range.start, REASON);
            report.edit(range.start, range, "");
        }
    }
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
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "vertical_whitespace_closing_braces";

    #[test]
    fn blank_lines_after_a_comment_are_removed() {
        assert_eq!(
            fixed(RULE, "a {\n  b // b\n\n  // c\n\n \n  }\n"),
            "a {\n  b // b\n\n  // c\n  }\n"
        );
    }

    #[test]
    fn a_line_with_more_than_brackets_can_be_ignored() {
        let source = "a([\n\n  ].b(c {\n\n  }))\n";
        assert_eq!(positions(RULE, source), [(2, 1), (4, 1)]);
        let options = "{only_enforce_before_trivial_lines: true}";
        assert_eq!(positions_with(RULE, options, source), [(4, 1)]);
    }
}
