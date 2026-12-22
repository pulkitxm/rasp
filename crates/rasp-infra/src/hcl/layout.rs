use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation as _;

use super::lexer::Kind;
use crate::limit;

#[derive(Debug, Clone)]
pub(super) struct Piece<'a> {
    pub(super) kind: Kind,
    pub(super) text: Cow<'a, str>,
}

struct Line<'p, 'a> {
    pieces: &'p [Piece<'a>],
    newline: &'p str,
    indent: usize,
    assign: Option<usize>,
    comment: Option<usize>,
    pad_assign: usize,
    pad_comment: usize,
}

const MAX_OUTPUT: usize = 1 << 26;

pub(super) fn layout(pieces: &[Piece<'_>]) -> Option<String> {
    let mut lines = split(pieces);
    mark_cells(&mut lines);
    indent(&mut lines);
    align(&mut lines);
    let size: usize = pieces.iter().map(|piece| piece.text.len() + 1).sum();
    let padding: usize = lines
        .iter()
        .map(|line| line.pad_assign + line.pad_comment)
        .sum();
    if padding > MAX_OUTPUT.max(size) {
        return None;
    }
    let mut output = String::with_capacity(size);
    for line in &lines {
        if limit::step() {
            break;
        }
        if !line.pieces.is_empty() {
            push_spaces(&mut output, line.indent * 2);
        }
        for (index, piece) in line.pieces.iter().enumerate() {
            if space_at(line.pieces, index) {
                output.push(' ');
            }
            if line.assign == Some(index) {
                push_spaces(&mut output, line.pad_assign);
            }
            if line.comment == Some(index) {
                push_spaces(&mut output, line.pad_comment);
            }
            output.push_str(&piece.text);
        }
        output.push_str(line.newline);
    }
    Some(output)
}

fn push_spaces(output: &mut String, count: usize) {
    output.extend(std::iter::repeat_n(' ', count));
}

fn split<'p, 'a>(pieces: &'p [Piece<'a>]) -> Vec<Line<'p, 'a>> {
    pieces
        .split_inclusive(|piece| piece.kind == Kind::Newline)
        .map(|line| {
            let (content, newline) = match line {
                [content @ .., last] if last.kind == Kind::Newline => (content, last.text.as_ref()),
                _ => (line, ""),
            };
            Line {
                pieces: content,
                newline,
                indent: 0,
                assign: None,
                comment: None,
                pad_assign: 0,
                pad_comment: 0,
            }
        })
        .collect()
}

fn nesting(pieces: &[Piece<'_>]) -> (usize, usize) {
    let opened = pieces.iter().filter(|piece| piece.kind.opens()).count();
    let closed = pieces.iter().filter(|piece| piece.kind.closes()).count();
    (opened, closed)
}

fn mark_cells(lines: &mut [Line<'_, '_>]) {
    for line in lines.iter_mut() {
        line.comment = line
            .pieces
            .iter()
            .rposition(|piece| match piece.kind {
                Kind::LineComment => true,
                Kind::BlockComment => line.newline.is_empty(),
                _ => false,
            })
            .filter(|index| *index > 0 && index + 1 == line.pieces.len());
        line.assign = line
            .pieces
            .iter()
            .position(|piece| piece.kind == Kind::Assign)
            .filter(|index| {
                let (opened, closed) = nesting(line.pieces.get(*index..).unwrap_or_default());
                opened == closed
            });
    }
}

fn close(stack: &mut Vec<usize>, mut closing: usize) {
    while closing > 0
        && let Some(top) = stack.last_mut()
    {
        if *top > closing {
            *top -= closing;
            return;
        }
        closing -= *top;
        _ = stack.pop();
    }
}

fn indent(lines: &mut [Line<'_, '_>]) {
    let mut stack: Vec<usize> = Vec::new();
    for line in lines {
        let counted = line
            .assign
            .and_then(|index| line.pieces.get(..index))
            .unwrap_or(line.pieces)
            .split(|piece| piece.kind == Kind::OpenHeredoc)
            .next()
            .unwrap_or_default();
        let (opened, closed) = nesting(counted);
        close(&mut stack, closed.saturating_sub(opened));
        line.indent = stack.len();
        if opened > closed {
            stack.push(opened - closed);
        }
    }
}

fn width(pieces: &[Piece<'_>]) -> usize {
    pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| graphemes(&piece.text) + usize::from(space_at(pieces, index)))
        .sum()
}

fn graphemes(text: &str) -> usize {
    if text.is_ascii() && !text.contains('\r') {
        text.len()
    } else {
        text.graphemes(true).count()
    }
}

fn align(lines: &mut [Line<'_, '_>]) {
    for group in lines.chunk_by_mut(|left, right| left.assign.is_some() && right.assign.is_some()) {
        let widths = |line: &Line<'_, '_>| {
            line.assign
                .and_then(|index| line.pieces.get(..index))
                .map_or(0, |pieces| width(pieces) + line.indent * 2)
        };
        let widest = group.iter().map(widths).max().unwrap_or(0);
        for line in group {
            line.pad_assign = widest - widths(line);
        }
    }
    for group in lines.chunk_by_mut(|left, right| left.comment.is_some() && right.comment.is_some())
    {
        let widths = |line: &Line<'_, '_>| {
            line.comment
                .and_then(|index| line.pieces.get(..index))
                .map_or(0, |pieces| {
                    width(pieces) + line.indent * 2 + line.pad_assign
                })
        };
        let widest = group.iter().map(widths).max().unwrap_or(0);
        for line in group {
            line.pad_comment = widest - widths(line);
        }
    }
}

const fn ends_value(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Ident
            | Kind::In
            | Kind::Number
            | Kind::BlockComment
            | Kind::Arrow
            | Kind::CloseQuote
            | Kind::CloseHeredoc
            | Kind::CloseBrace
            | Kind::CloseBracket
            | Kind::CloseParen
            | Kind::Interpolation
            | Kind::Directive
            | Kind::TemplateEnd
    )
}

fn space_at(pieces: &[Piece<'_>], index: usize) -> bool {
    let kind = |back: usize| {
        index
            .checked_sub(back)
            .and_then(|at| pieces.get(at))
            .map(|piece| piece.kind)
    };
    let (Some(left), Some(right)) = (kind(1), kind(0)) else {
        return false;
    };
    let joins_numbers = left == Kind::Number
        && right == Kind::Dot
        && pieces
            .get(index + 1)
            .is_some_and(|piece| piece.kind == Kind::Number);
    joins_numbers || space(kind(2), left, right)
}

#[expect(
    clippy::match_same_arms,
    reason = "the rules are ordered, and an earlier rule wins"
)]
fn space(before: Option<Kind>, left: Kind, right: Kind) -> bool {
    let left = if left == Kind::In && !matches!(before, Some(Kind::Ident | Kind::In)) {
        Kind::Ident
    } else {
        left
    };
    match (left, right) {
        (_, Kind::Newline | Kind::End) => false,
        (Kind::OpenQuote | Kind::Literal | Kind::OpenHeredoc, _)
        | (_, Kind::Literal | Kind::CloseQuote | Kind::CloseHeredoc)
        | (Kind::TemplateEnd, Kind::Interpolation | Kind::Directive) => false,
        (_, Kind::LineComment)
        | (Kind::In, Kind::TemplateEnd | Kind::CloseBracket | Kind::CloseParen) => true,
        (Kind::OpenBrace, Kind::CloseBrace) => false,
        (_, Kind::Comma | Kind::Dot | Kind::Ellipsis | Kind::DoubleColon)
        | (Kind::Dot | Kind::DoubleColon | Kind::Bang, _) => false,
        (Kind::Comma, _) => true,
        (Kind::OpenBracket | Kind::OpenParen, _) | (_, Kind::CloseBracket | Kind::CloseParen) => {
            false
        }
        (Kind::Interpolation | Kind::Directive, right) => right == Kind::OpenBrace,
        (left, Kind::TemplateEnd) => left == Kind::CloseBrace,
        (Kind::Ident | Kind::In, Kind::OpenParen) => false,
        (
            Kind::Ident | Kind::Number | Kind::CloseBracket | Kind::CloseParen | Kind::CloseBrace,
            Kind::OpenBracket,
        ) => false,
        (Kind::Minus, _) => before.is_some_and(ends_value),
        _ => true,
    }
}
