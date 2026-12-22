use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation as _;

use super::lexer::Kind;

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

pub(super) fn layout(pieces: &[Piece<'_>]) -> String {
    let mut lines = split(pieces);
    indent(&mut lines);
    align(&mut lines);
    let size = pieces.iter().map(|piece| piece.text.len() + 1).sum();
    let mut output = String::with_capacity(size);
    for line in &lines {
        if !line.pieces.is_empty() {
            push_spaces(&mut output, line.indent * 2);
        }
        let mut before = None;
        for (index, piece) in line.pieces.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|at| line.pieces.get(at));
            if let Some(previous) = previous
                && space(before, previous.kind, piece.kind)
            {
                output.push(' ');
            }
            if line.assign == Some(index) {
                push_spaces(&mut output, line.pad_assign);
            }
            if line.comment == Some(index) {
                push_spaces(&mut output, line.pad_comment);
            }
            output.push_str(&piece.text);
            before = previous.map(|piece| piece.kind);
        }
        output.push_str(line.newline);
    }
    output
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
    let mut opened = 0_usize;
    let mut closed = 0_usize;
    for piece in pieces {
        match piece.kind {
            Kind::OpenBrace
            | Kind::OpenBracket
            | Kind::OpenParen
            | Kind::Interpolation
            | Kind::Directive => opened += 1,
            Kind::CloseBrace | Kind::CloseBracket | Kind::CloseParen | Kind::TemplateEnd => {
                closed += 1;
            }
            _ => {}
        }
    }
    (opened, closed)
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
            .pieces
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
    let mut width = 0;
    let mut before = None;
    let mut previous: Option<Kind> = None;
    for piece in pieces {
        if let Some(previous) = previous {
            width += usize::from(space(before, previous, piece.kind));
        }
        width += graphemes(&piece.text);
        before = previous;
        previous = Some(piece.kind);
    }
    width
}

fn graphemes(text: &str) -> usize {
    if text.is_ascii() && !text.contains('\r') {
        text.len()
    } else {
        text.graphemes(true).count()
    }
}

fn align(lines: &mut [Line<'_, '_>]) {
    for line in lines.iter_mut() {
        line.comment = line
            .pieces
            .iter()
            .position(|piece| piece.kind == Kind::LineComment)
            .filter(|index| *index > 0);
        line.assign = line
            .pieces
            .iter()
            .position(|piece| piece.kind == Kind::Assign)
            .filter(|index| {
                let (opened, closed) = nesting(line.pieces.get(*index..).unwrap_or_default());
                opened == closed
            });
    }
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
            | Kind::Number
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

fn space(before: Option<Kind>, left: Kind, right: Kind) -> bool {
    match (left, right) {
        (_, Kind::Newline | Kind::End) => false,
        (Kind::OpenQuote | Kind::Literal | Kind::OpenHeredoc, _)
        | (_, Kind::Literal | Kind::CloseQuote | Kind::CloseHeredoc)
        | (Kind::TemplateEnd, Kind::Interpolation | Kind::Directive) => false,
        (_, Kind::LineComment) => true,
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
