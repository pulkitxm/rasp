use std::ops::Range;

use crate::syntax::{TokenSyntax, Trivia, TriviaPiece};

pub fn has_blank_line(trivia: Trivia<'_>) -> bool {
    blank_line_end(trivia).is_some()
}

pub fn blank_line_end(trivia: Trivia<'_>) -> Option<usize> {
    let mut position = 0;
    let mut newlines = 0;
    let mut end = None;
    for piece in trivia {
        position += piece.byte_len();
        if let Some(count) = newline_count(*piece) {
            newlines += count;
            if newlines > 1 {
                end = Some(position);
            }
        } else if !piece.is_whitespace() {
            newlines = 0;
        }
    }
    end
}

const fn newline_count(piece: TriviaPiece<'_>) -> Option<usize> {
    match piece {
        TriviaPiece::CarriageReturns(count)
        | TriviaPiece::CarriageReturnLineFeeds(count)
        | TriviaPiece::Newlines(count) => Some(count),
        _ => None,
    }
}

pub fn starts_line(token: TokenSyntax<'_>) -> bool {
    token
        .leading_trivia()
        .iter()
        .any(|piece| piece.is_newline())
        || token.previous_token().is_none_or(|previous| {
            previous
                .trailing_trivia()
                .iter()
                .any(|piece| piece.is_newline())
        })
}

pub fn newlines(trivia: &[TriviaPiece<'_>]) -> usize {
    trivia
        .iter()
        .filter_map(|piece| newline_count(*piece))
        .sum()
}

pub fn blank_lines(blanks: &[TriviaPiece<'_>], start: usize) -> Option<Range<usize>> {
    let mut position = start;
    let mut first = None;
    let mut last = start;
    for piece in blanks {
        let length = piece.byte_len();
        if let Some(count) = newline_count(*piece) {
            first.get_or_insert(position + length.checked_div(count).unwrap_or(length));
            last = position + length;
        }
        position += length;
    }
    first.filter(|first| *first < last).map(|first| first..last)
}
