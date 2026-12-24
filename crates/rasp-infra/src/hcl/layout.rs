use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;

use super::lexer::Kind;
use crate::limit;

const INDENT: usize = 2;
const MOST_PADDING: usize = 64_000_000;
const PADDING_PER_BYTE: usize = 8;

#[derive(Debug, Clone)]
pub(super) struct Piece<'a> {
    pub(super) kind: Kind,
    pub(super) text: Cow<'a, str>,
}

struct Word<'p> {
    kind: Kind,
    text: &'p str,
    width: usize,
    gap: usize,
}

type Finder = fn(&[Word<'_>]) -> Option<usize>;

pub(super) fn layout(pieces: &[Piece<'_>]) -> Option<String> {
    let mut words = space(pieces);
    let size: usize = words.iter().map(|word| word.text.len()).sum();
    let mut padding = MOST_PADDING.max(size.saturating_mul(PADDING_PER_BYTE));
    indent(&mut words, &mut padding)?;
    for finder in [assignment as Finder, trailing_comment] {
        align(&mut words, finder, &mut padding)?;
    }
    Some(write(&words))
}

fn write(words: &[Word<'_>]) -> String {
    let size = words.iter().map(|word| word.gap + word.text.len()).sum();
    let mut output = String::with_capacity(size);
    for word in words {
        if limit::step() {
            break;
        }
        output.extend(std::iter::repeat_n(' ', word.gap));
        output.push_str(word.text);
    }
    output
}

fn width(text: &str) -> usize {
    if text.bytes().all(|byte| byte.is_ascii() && byte != b'\r') {
        text.len()
    } else {
        text.graphemes(true)
            .map(|cluster| 1 + joined_consonants(cluster))
            .sum()
    }
}

fn joined_consonants(cluster: &str) -> usize {
    let letters = cluster.chars().skip(1);
    cluster
        .chars()
        .zip(letters)
        .filter(|(mark, letter)| letter.is_alphabetic() && is_mark(*mark) && !is_mark(*letter))
        .count()
}

fn is_mark(character: char) -> bool {
    let after_letter = String::from_iter(['a', character]);
    after_letter.graphemes(true).nth(1).is_none()
}

fn space<'p>(pieces: &'p [Piece<'_>]) -> Vec<Word<'p>> {
    let mut earlier = Kind::Newline;
    let mut left = Kind::Newline;
    let later = pieces.iter().skip(1).map(|piece| Some(piece.kind));
    let word = |(piece, next): (&'p Piece<'_>, Option<Kind>)| {
        let right = piece.kind;
        let is_apart = joins_numbers(left, right, next) || !touches(earlier, left, right);
        let gap = usize::from(is_apart);
        (earlier, left) = (left, right);
        Word {
            kind: right,
            text: &piece.text,
            width: width(&piece.text),
            gap,
        }
    };
    pieces.iter().zip(later.chain([None])).map(word).collect()
}

fn joins_numbers(left: Kind, right: Kind, next: Option<Kind>) -> bool {
    left == Kind::Number && right == Kind::Dot && next == Some(Kind::Number)
}

fn touches(earlier: Kind, left: Kind, right: Kind) -> bool {
    let after_keyword = left == Kind::In && is_name(earlier);
    let is_sign = left == Kind::Minus && expects_operand(earlier);
    match right {
        _ if is_verbatim(left, right) => true,
        Kind::LineComment => false,
        _ if is_sign || holds_next(left) => true,
        _ if matches!(left, Kind::Interpolation | Kind::Directive) => right != Kind::OpenBrace,
        Kind::Comma | Kind::Dot | Kind::Ellipsis => true,
        Kind::CloseParen => left != Kind::Comma,
        Kind::CloseBracket => left != Kind::Comma && !after_keyword,
        Kind::CloseBrace => left == Kind::OpenBrace,
        Kind::TemplateEnd => left != Kind::CloseBrace && !after_keyword,
        Kind::OpenParen | Kind::DoubleColon => is_name(left),
        Kind::OpenBracket => is_indexed(left) && !after_keyword,
        _ => left == Kind::DoubleColon && right != Kind::BlockComment,
    }
}

fn is_verbatim(left: Kind, right: Kind) -> bool {
    matches!(
        left,
        Kind::OpenHeredoc | Kind::OpenQuote | Kind::Literal | Kind::TemplateEnd
    ) || right == Kind::Newline
}

fn holds_next(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::OpenParen | Kind::OpenBracket | Kind::Dot | Kind::Bang
    )
}

fn is_name(kind: Kind) -> bool {
    matches!(kind, Kind::Ident | Kind::In)
}

fn is_indexed(kind: Kind) -> bool {
    is_name(kind)
        || matches!(
            kind,
            Kind::Number | Kind::CloseParen | Kind::CloseBracket | Kind::CloseBrace
        )
}

fn expects_operand(earlier: Kind) -> bool {
    matches!(
        earlier,
        Kind::Newline
            | Kind::OpenParen
            | Kind::OpenBracket
            | Kind::OpenBrace
            | Kind::Comma
            | Kind::Colon
            | Kind::Question
            | Kind::Assign
            | Kind::Bang
            | Kind::Plus
            | Kind::Minus
            | Kind::Star
            | Kind::Slash
            | Kind::Percent
            | Kind::Equal
            | Kind::NotEqual
            | Kind::Less
            | Kind::LessEqual
            | Kind::Greater
            | Kind::GreaterEqual
            | Kind::And
            | Kind::Or
    )
}

fn lines<'w, 'p>(words: &'w mut [Word<'p>]) -> impl Iterator<Item = &'w mut [Word<'p>]> {
    words.split_inclusive_mut(|word| word.kind == Kind::Newline)
}

struct Brackets {
    opened: usize,
    closed: usize,
}

impl Brackets {
    fn of(words: &[Word<'_>]) -> Self {
        let count = |test: fn(Kind) -> bool| words.iter().filter(|word| test(word.kind)).count();
        Self {
            opened: count(Kind::opens),
            closed: count(Kind::closes),
        }
    }
}

fn indent(words: &mut [Word<'_>], padding: &mut usize) -> Option<()> {
    let mut levels: Vec<usize> = Vec::new();
    for line in lines(words) {
        let brackets = Brackets::of(before_heredoc(before_value(line)));
        let mut to_close = brackets.closed.saturating_sub(brackets.opened);
        while to_close > 0
            && let Some(level) = levels.last_mut()
        {
            let closed = to_close.min(*level);
            to_close -= closed;
            *level -= closed;
            if *level == 0 {
                levels.pop();
            }
        }
        if let Some(first) = line.first_mut()
            && first.kind != Kind::Newline
        {
            first.gap = levels.len() * INDENT;
            *padding = padding.checked_sub(first.gap)?;
        }
        if brackets.opened > brackets.closed {
            levels.push(brackets.opened - brackets.closed);
        }
    }
    Some(())
}

fn before_value<'w, 'p>(line: &'w [Word<'p>]) -> &'w [Word<'p>] {
    assignment(line)
        .and_then(|at| line.get(..at))
        .unwrap_or(line)
}

fn before_heredoc<'w, 'p>(words: &'w [Word<'p>]) -> &'w [Word<'p>] {
    words
        .split(|word| word.kind == Kind::OpenHeredoc)
        .next()
        .unwrap_or_default()
}

fn assignment(line: &[Word<'_>]) -> Option<usize> {
    let at = line.iter().position(|word| word.kind == Kind::Assign)?;
    let value = Brackets::of(line.get(at..)?);
    (value.opened == value.closed).then_some(at)
}

fn trailing_comment(line: &[Word<'_>]) -> Option<usize> {
    let ends_file = line
        .last()
        .is_some_and(|word| word.kind == Kind::BlockComment);
    let at = line.iter().rposition(|word| {
        word.kind == Kind::LineComment || (ends_file && word.kind == Kind::BlockComment)
    })?;
    (at > 0).then_some(at)
}

fn align(words: &mut [Word<'_>], finder: Finder, padding: &mut usize) -> Option<()> {
    let mut neighbours = Vec::new();
    for line in lines(words) {
        let at = finder(line);
        let parts = at.and_then(|at| line.split_at_mut_checked(at));
        if let Some((before, [aligned, ..])) = parts {
            let width: usize = before.iter().map(|word| word.gap + word.width).sum();
            neighbours.push((width, &mut aligned.gap));
        } else {
            pad(&mut neighbours, padding)?;
        }
    }
    pad(&mut neighbours, padding)
}

fn pad(neighbours: &mut Vec<(usize, &mut usize)>, padding: &mut usize) -> Option<()> {
    let widest = neighbours.iter().map(|(width, _)| *width).max();
    for (width, gap) in neighbours.drain(..) {
        let missing = widest.unwrap_or(width) - width;
        *padding = padding.checked_sub(missing)?;
        *gap = missing + 1;
    }
    Some(())
}
