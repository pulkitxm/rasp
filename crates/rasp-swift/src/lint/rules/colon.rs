use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{SyntaxKind, TokenKind, TokenSyntax, Trivia, TriviaPiece};

pub const RULE: Rule = Rule::warning("colon", check);

const REASON: &str = "Colons should be next to the identifier when specifying a type and next to the key in dictionary literals";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let is_flexible = options.bool("flexible_right_spacing", false);
    let checks_dictionaries = options.bool("apply_to_dictionaries", true);
    for triple in file.tokens.windows(3) {
        let [previous, colon, next] = triple else {
            continue;
        };
        if colon.token_kind() != TokenKind::Colon {
            continue;
        }
        let Some(parent) = colon.parent().map(|node| node.kind()) else {
            continue;
        };
        if is_skipped(parent) || (parent == SyntaxKind::DictionaryElement && !checks_dictionaries) {
            continue;
        }
        if has_space_before(*previous) {
            let start = previous.end_position_before_trailing_trivia();
            report.at(start, REASON);
            correct(file, report, start, start..colon.end_position(), ": ");
        } else if is_badly_followed(*colon, *next, is_flexible || is_case_label(parent))
            && !is_empty_dictionary(*previous, *colon, *next)
        {
            let start = colon.end_position_before_trailing_trivia();
            let end = start + leading_spaces(colon.trailing_trivia());
            report.at(colon.position(), REASON);
            correct(file, report, colon.position(), start..end, " ");
        }
    }
}

fn is_skipped(parent: SyntaxKind) -> bool {
    matches!(
        parent,
        SyntaxKind::TernaryExpr
            | SyntaxKind::UnresolvedTernaryExpr
            | SyntaxKind::DeclNameArgument
            | SyntaxKind::ObjCSelectorPiece
            | SyntaxKind::OperatorPrecedenceAndTypes
    )
}

fn is_case_label(parent: SyntaxKind) -> bool {
    matches!(
        parent,
        SyntaxKind::SwitchCaseLabel | SyntaxKind::SwitchDefaultLabel
    )
}

fn has_space_before(previous: TokenSyntax<'_>) -> bool {
    let trivia = previous.trailing_trivia();
    !trivia.is_empty()
        && !trivia.iter().any(|piece| {
            matches!(
                piece,
                TriviaPiece::BlockComment(_) | TriviaPiece::DocBlockComment(_)
            )
        })
}

fn is_badly_followed(colon: TokenSyntax<'_>, next: TokenSyntax<'_>, is_flexible: bool) -> bool {
    let trivia = colon.trailing_trivia();
    let is_on_same_line = !next.leading_trivia().iter().any(|piece| piece.is_newline());
    is_on_same_line
        && !matches!(trivia, [TriviaPiece::Spaces(1), ..])
        && !(is_flexible && !trivia.is_empty())
}

fn is_empty_dictionary(
    previous: TokenSyntax<'_>,
    colon: TokenSyntax<'_>,
    next: TokenSyntax<'_>,
) -> bool {
    previous.token_kind() == TokenKind::LeftSquare
        && next.token_kind() == TokenKind::RightSquare
        && previous.end_position_before_trailing_trivia() == colon.start_position()
        && colon.end_position_before_trailing_trivia() == next.start_position()
}

fn leading_spaces(trivia: Trivia<'_>) -> usize {
    match trivia {
        [TriviaPiece::Spaces(count), ..] => *count,
        _ => 0,
    }
}

fn correct(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    position: usize,
    range: Range<usize>,
    text: &str,
) {
    if file.comments_between(range.start, range.end).is_empty() {
        report.edit(position, range, text);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn a_fix_keeps_comments_next_to_a_colon() {
        let source = "let a : /* b */ Int\nlet c // d\n  : Int\n";
        assert_eq!(positions("colon", "", source), [(1, Some(6)), (2, Some(6))]);
        assert_eq!(fixed("colon", "", source), source);
    }

    #[test]
    fn a_colon_on_its_own_line_keeps_its_place() {
        let source = "let a\n  :Int\n";
        assert_eq!(positions("colon", "", source), [(1, Some(6))]);
        assert_eq!(fixed("colon", "", source), "let a\n  : Int\n");
    }
}
