use super::file::File;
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

pub fn indentation(file: &File<'_>, position: usize) -> usize {
    let line = file.lines.get(file.line_number(position) - 1);
    line.map_or(0, |line| {
        line.text
            .chars()
            .take_while(|character| matches!(character, ' ' | '\t'))
            .count()
    })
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
