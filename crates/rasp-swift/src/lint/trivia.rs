use std::ops::Range;

use super::file::File;
use super::report::Report;
use crate::syntax::{TokenSyntax, Trivia, TriviaPiece};

pub fn has_newline(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_newline())
}

pub fn has_comment(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_comment())
}

pub fn length_through(trivia: Trivia<'_>, last: usize) -> usize {
    trivia
        .iter()
        .take(last + 1)
        .map(|piece| piece.byte_len())
        .sum()
}

pub fn has_block_comment(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| {
        matches!(
            piece,
            TriviaPiece::BlockComment(_) | TriviaPiece::DocBlockComment(_)
        )
    })
}

pub fn edit_unless_commented(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    violation: usize,
    range: Range<usize>,
    text: &str,
) {
    if file.comments_between(range.start, range.end).is_empty() {
        report.edit(violation, range, text);
    }
}

pub fn ends_line(brace: TokenSyntax<'_>) -> bool {
    let is_last = brace.next_token().is_none_or(|next| {
        next.leading_trivia()
            .first()
            .is_some_and(|piece| piece.is_newline())
    });
    is_last && !has_block_comment(brace.trailing_trivia())
}
