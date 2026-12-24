use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::blank_lines;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureSignatureSyntax, TokenKind, TokenSyntax};

pub const RULE: Rule = Rule::warning("vertical_whitespace_opening_braces", check).opt_in();

const REASON: &str = "Don't include vertical whitespace (empty line) after opening braces";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for pair in file.tokens.windows(2) {
        let [opening, next] = pair else {
            continue;
        };
        if !is_opening(file, *opening) {
            continue;
        }
        let blanks: Vec<_> = opening
            .trailing_trivia()
            .iter()
            .chain(next.leading_trivia())
            .take_while(|piece| piece.is_whitespace())
            .copied()
            .collect();
        let start = opening.end_position_before_trailing_trivia();
        if let Some(range) = blank_lines(&blanks, start) {
            report.at(range.start, REASON);
            report.edit(range.start, range, "");
        }
    }
}

fn is_opening(file: &File<'_>, token: TokenSyntax<'_>) -> bool {
    match token.token_kind() {
        TokenKind::LeftBrace | TokenKind::LeftParen | TokenKind::LeftSquare => true,
        TokenKind::Keyword => {
            token
                .parent()
                .is_some_and(|parent| parent.is::<ClosureSignatureSyntax<'_>>())
                && file
                    .source
                    .get(file.line_start(token.start_position())..token.start_position())
                    .is_some_and(|line| line.contains(['{', '(', '[']))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "vertical_whitespace_opening_braces";

    #[test]
    fn blank_lines_are_removed_with_their_spaces() {
        assert_eq!(
            fixed(RULE, "a { b in\n  \n\n  [ \n\n    // c\n\n    d]\n}\n"),
            "a { b in\n  [ \n    // c\n\n    d]\n}\n"
        );
    }

    #[test]
    fn blank_lines_after_a_comment_may_stay() {
        assert_eq!(
            positions(RULE, "a { // b\n\n  c\n}\nfor d in\n\n  e {}"),
            []
        );
    }

    #[test]
    fn lines_can_end_with_a_carriage_return() {
        assert_eq!(fixed(RULE, "a {\r\n\r\n  b\r\n}"), "a {\r\n  b\r\n}");
        assert_eq!(positions(RULE, "a {\r\n  b\r\n}"), []);
    }
}
