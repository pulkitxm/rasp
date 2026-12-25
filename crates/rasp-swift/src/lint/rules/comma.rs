use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, TriviaPiece};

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
        let trivia_before = previous.trailing_trivia();
        let has_space_before = !trivia_before.is_empty()
            && !trivia_before
                .iter()
                .any(|piece| matches!(piece, TriviaPiece::BlockComment(_)));
        let is_badly_followed = next.leading_trivia().is_empty()
            && next.token_kind() != TokenKind::EndOfFile
            && !matches!(comma.trailing_trivia(), [TriviaPiece::Spaces(1), ..]);
        if !has_space_before && !is_badly_followed {
            continue;
        }
        let position = if has_space_before {
            start
        } else {
            comma.start_position()
        };
        report.at(position, REASON);
        if has_space_before
            && !trivia_before
                .iter()
                .chain(comma.leading_trivia())
                .any(|piece| piece.is_comment())
        {
            report.edit(position, start..comma.start_position(), "");
        }
        if is_badly_followed {
            let end = comma.end_position_before_trailing_trivia();
            let blanks: usize = comma
                .trailing_trivia()
                .iter()
                .take_while(|piece| piece.is_space_or_tab())
                .map(|piece| piece.byte_len())
                .sum();
            report.edit(position, end..end + blanks, " ");
        }
    }
}
