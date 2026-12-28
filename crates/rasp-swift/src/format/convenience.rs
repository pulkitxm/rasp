use crate::arena::Arena;
use crate::syntax::{
    DeclModifierListSyntax, DeclModifierSyntax, Keyword, Raw, RawToken, Syntax, SyntaxCollection,
    Trivia, TriviaPiece,
};

pub fn without_comments(node: Syntax<'_>) -> Syntax<'_> {
    node.arena()
        .root(raw_without_comments(node.arena(), node.raw()))
}

fn raw_without_comments<'a>(arena: &'a Arena, raw: Raw<'a>) -> Raw<'a> {
    if let Some(token) = raw.token() {
        if !has_any_comments(token.leading) && !has_any_comments(token.trailing) {
            return raw;
        }
        let plain = |trivia: Trivia<'a>| {
            let pieces = trivia.iter().copied().filter(|piece| !piece.is_comment());
            arena.slice(&pieces.collect::<Vec<_>>())
        };
        return arena.raw_token(RawToken {
            leading: plain(token.leading),
            trailing: plain(token.trailing),
            ..*token
        });
    }
    let children = raw.children().iter();
    let children: Vec<_> = children
        .map(|child| child.map(|child| raw_without_comments(arena, child)))
        .collect();
    arena.raw_layout(raw.kind, &children)
}

pub fn has_any_comments(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_comment())
}

pub fn has_line_comment(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| matches!(piece, TriviaPiece::LineComment(_)))
}

pub fn without_leading_spaces(trivia: Trivia<'_>) -> Trivia<'_> {
    let start = trivia
        .iter()
        .position(|piece| !piece.is_space_or_tab())
        .unwrap_or(trivia.len());
    trivia.get(start..).unwrap_or(trivia)
}

pub fn without_last_line(trivia: Trivia<'_>) -> Trivia<'_> {
    trivia
        .iter()
        .rposition(|piece| piece.is_newline())
        .and_then(|last| trivia.get(..last))
        .unwrap_or(trivia)
}

pub const fn is_newlines_piece(piece: &TriviaPiece<'_>) -> bool {
    matches!(piece, TriviaPiece::Newlines(_))
}

pub fn contains_newlines(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(is_newlines_piece)
}

pub fn contains_spaces(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_space_or_tab())
}

pub fn multiline_string_continuation(trivia: Trivia<'_>) -> Option<String> {
    let mut result = String::new();
    for piece in trivia {
        if matches!(piece, TriviaPiece::Backslashes(_) | TriviaPiece::Pounds(_)) {
            piece.write_to(&mut result);
        }
    }
    (!result.is_empty()).then_some(result)
}

pub fn trimming_superfluous_newlines<'a>(
    arena: &'a Arena,
    trivia: Trivia<'a>,
    from_closing_brace: bool,
) -> (Trivia<'a>, usize) {
    let mut trimmed = 0;
    let mut pending_newline_count = 0;
    let mut pieces: Vec<TriviaPiece<'a>> = Vec::with_capacity(trivia.len());
    for (index, piece) in trivia.iter().copied().enumerate() {
        let is_last = index + 1 == trivia.len();
        if let TriviaPiece::Newlines(count) = piece {
            if from_closing_brace {
                if is_last {
                    trimmed += count - 1;
                    pieces.push(TriviaPiece::Newlines(1));
                } else {
                    pending_newline_count += count;
                }
            } else if pieces.last().is_some_and(is_newlines_piece) {
                trimmed += count;
            } else if index == 0 {
                trimmed += count - 1;
                pieces.push(TriviaPiece::Newlines(1));
            } else {
                pieces.push(piece);
            }
            continue;
        }
        let is_between_newlines = || {
            let previous = index.checked_sub(1).and_then(|index| trivia.get(index));
            previous.is_some_and(is_newlines_piece)
                && trivia.get(index + 1).is_some_and(is_newlines_piece)
        };
        if piece.is_space_or_tab() && is_between_newlines() {
            continue;
        }
        if pending_newline_count > 0 {
            if is_last {
                pieces.push(TriviaPiece::Newlines(1));
            } else {
                pieces.push(TriviaPiece::Newlines(pending_newline_count));
                pending_newline_count = 0;
            }
        }
        pieces.push(piece);
    }
    (arena.slice(&pieces), trimmed)
}

pub fn with_children<'a>(node: Syntax<'a>, children: &[(usize, Option<Syntax<'a>>)]) -> Syntax<'a> {
    let mut layout = node.raw().children().to_vec();
    for (index, child) in children {
        node.arena()
            .set_child(&mut layout, *index, child.map(Syntax::raw));
    }
    with_layout(node, &layout)
}

pub fn with_layout<'a>(node: Syntax<'a>, layout: &[Option<Raw<'a>>]) -> Syntax<'a> {
    let current = node.raw().children();
    let unchanged = current.len() == layout.len()
        && current
            .iter()
            .zip(layout)
            .all(|(old, new)| match (old, new) {
                (Some(old), Some(new)) => std::ptr::eq(*old, *new),
                (None, None) => true,
                _ => false,
            });
    if unchanged {
        return node;
    }
    node.arena()
        .root(node.arena().raw_layout(node.kind(), layout))
}

pub fn joined<'a>(arena: &'a Arena, first: Trivia<'a>, second: Trivia<'a>) -> Trivia<'a> {
    if first.is_empty() {
        return second;
    }
    if second.is_empty() {
        return first;
    }
    arena.slice(&[first, second].concat())
}

pub fn all_preceding_trivia(node: Syntax<'_>) -> Trivia<'_> {
    let previous = node
        .previous_token()
        .map_or(&[] as Trivia<'_>, |token| token.trailing_trivia());
    joined(node.arena(), previous, node.leading_trivia())
}

pub fn all_following_trivia(node: Syntax<'_>) -> Trivia<'_> {
    let next = node
        .next_token()
        .map_or(&[] as Trivia<'_>, |token| token.leading_trivia());
    joined(node.arena(), node.trailing_trivia(), next)
}

pub fn has_preceding_line_comment(node: Syntax<'_>) -> bool {
    has_line_comment(node.leading_trivia())
        || node
            .previous_token()
            .is_some_and(|token| has_line_comment(token.trailing_trivia()))
}

pub fn has_any_preceding_comment(node: Syntax<'_>) -> bool {
    has_any_comments(node.leading_trivia())
        || node
            .previous_token()
            .is_some_and(|token| has_any_comments(token.trailing_trivia()))
}

pub fn access_level_modifier(
    modifiers: DeclModifierListSyntax<'_>,
) -> Option<DeclModifierSyntax<'_>> {
    modifiers.iter().find(|modifier| {
        matches!(
            modifier.name().keyword(),
            Some(
                Keyword::Public
                    | Keyword::Private
                    | Keyword::Fileprivate
                    | Keyword::Internal
                    | Keyword::Package
            )
        )
    })
}

pub fn contains_modifier(modifiers: DeclModifierListSyntax<'_>, keywords: &[Keyword]) -> bool {
    modifiers.iter().any(|modifier| {
        modifier
            .name()
            .keyword()
            .is_some_and(|keyword| keywords.contains(&keyword))
    })
}

pub fn removing_modifiers<'a>(
    modifiers: DeclModifierListSyntax<'a>,
    keywords: &[Keyword],
) -> DeclModifierListSyntax<'a> {
    let kept: Vec<_> = modifiers
        .iter()
        .filter(|modifier| {
            !modifier
                .name()
                .keyword()
                .is_some_and(|keyword| keywords.contains(&keyword))
        })
        .collect();
    modifiers.with_elements(&kept)
}
