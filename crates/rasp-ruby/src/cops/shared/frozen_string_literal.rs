use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::magic_comment::{Keyword, MagicComment};
use crate::kind::Kind;

pub const FROZEN_STRING_LITERAL_ENABLED: &str = "# frozen_string_literal: true";

pub fn leading_magic_comments<'a>(cx: &Cx<'a>) -> impl Iterator<Item = MagicComment<'a>> + use<'a> {
    let code_line = cx
        .lexed_tokens()
        .iter()
        .find(|token| !token.is_comment())
        .map_or(usize::MAX, |token| cx.token_line(token));
    cx.lines()
        .take_while(move |(number, _)| *number < code_line)
        .map(|(_, line)| MagicComment::parse(line))
}

#[must_use]
pub fn has_frozen_string_literal_comment(cx: &Cx<'_>) -> bool {
    leading_magic_comments(cx).any(|comment| comment.frozen_string_literal().is_some())
}

#[must_use]
pub fn is_frozen_string_literal_specified(cx: &Cx<'_>) -> bool {
    leading_magic_comments(cx).any(|comment| comment.is_specified(Keyword::FrozenStringLiteral))
}

#[must_use]
pub fn is_frozen_string_literals_enabled(cx: &Cx<'_>) -> bool {
    leading_magic_comments(cx)
        .find(|comment| comment.is_specified(Keyword::FrozenStringLiteral))
        .map_or_else(
            || cx.all.string_literals_frozen_by_default() == Some(true),
            |comment| comment.frozen_string_literal() == Some(true),
        )
}

#[must_use]
pub fn is_frozen_string_literals_disabled(cx: &Cx<'_>) -> bool {
    leading_magic_comments(cx).any(|comment| comment.frozen_string_literal() == Some(false))
}

#[must_use]
pub fn is_frozen_string_literal(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let is_string = node.is(Kind::Str)
        || (node.is(Kind::Dstr)
            && (cx.ruby < 30
                || !node
                    .descendants()
                    .any(|n| n.is_any(&[Kind::Begin, Kind::Ivar, Kind::Cvar, Kind::Gvar]))));
    is_string && is_frozen_string_literals_enabled(cx)
}
