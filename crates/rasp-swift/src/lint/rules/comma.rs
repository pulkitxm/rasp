use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, Trivia, TriviaPiece};

pub const RULE: Rule = Rule::warning("comma", check);

const REASON: &str = "There should be no space before and one after any comma";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for triple in file.tokens.windows(3) {
        let [previous, comma, next] = triple else {
            continue;
        };
        if comma.token_kind() != TokenKind::Comma {
            continue;
        }
        let start = previous.end_position_before_trailing_trivia();
        let has_space_before = only_blanks(previous.trailing_trivia())
            && only_blanks(comma.leading_trivia())
            && comma.start_position() > start;
        let is_badly_followed = next.leading_trivia().is_empty()
            && next.token_kind() != TokenKind::EndOfFile
            && is_bad_space(comma.trailing_trivia());
        if !has_space_before && !is_badly_followed {
            continue;
        }
        let position = if has_space_before {
            start
        } else {
            comma.start_position()
        };
        report.at(position, REASON);
        if has_space_before {
            report.edit(position, start..comma.start_position(), "");
        }
        if is_badly_followed {
            let end = comma.end_position_before_trailing_trivia();
            report.edit(position, end..next.start_position(), " ");
        }
    }
}

fn only_blanks(trivia: Trivia<'_>) -> bool {
    trivia.iter().all(|piece| piece.is_space_or_tab())
}

fn is_bad_space(trivia: Trivia<'_>) -> bool {
    !matches!(trivia, [TriviaPiece::Spaces(1), ..]) && only_blanks(trivia)
}
