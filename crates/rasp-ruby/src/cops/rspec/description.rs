use std::borrow::Cow;

use crate::ast::Node;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::str_text;

#[must_use]
pub fn description_text(node: Node<'_>) -> Cow<'_, str> {
    match node.kind() {
        Kind::Str => str_text(node),
        Kind::Dstr => Cow::Owned(node.child_nodes().map(description_text).collect()),
        Kind::Sym => Cow::Borrowed(node.sym(0).unwrap_or_default()),
        _ => Cow::Borrowed(node.source()),
    }
}

#[must_use]
pub fn is_delimited(node: Node<'_>) -> bool {
    !node.is_heredoc() && node.loc_begin().is_some() && node.loc_end().is_some()
}

#[must_use]
pub fn without_outer_chars(node: Node<'_>) -> Range<'_> {
    node.range().adjust(1, -1)
}

fn quote_of(node: Node<'_>) -> Option<char> {
    let source = node.source();
    source
        .chars()
        .next()
        .filter(|first| matches!(first, '"' | '\'') && source.len() > 1 && source.ends_with(*first))
}

fn pieces(node: Node<'_>) -> Vec<Node<'_>> {
    if node.is(Kind::Dstr) && node.loc_begin().is_none() {
        node.child_nodes().flat_map(pieces).collect()
    } else {
        vec![node]
    }
}

fn has_interpolation_mark(text: &str) -> bool {
    ["#{", "#$", "#@"].iter().any(|mark| text.contains(mark)) || text.ends_with('#')
}

fn is_plain_in_quotes(node: Node<'_>, quote: char) -> bool {
    let mut literals = node.each_node().filter(|inner| inner.is(Kind::Str));
    quote == '\'' || !literals.any(|literal| has_interpolation_mark(&str_text(literal)))
}

#[must_use]
pub fn is_replaceable_with(node: Node<'_>, text: &str) -> bool {
    let Some(quote) = quote_of(node) else {
        return false;
    };
    let has_same_quotes = pieces(node)
        .into_iter()
        .all(|piece| quote_of(piece) == Some(quote));
    let is_free_of_escapes = if quote == '"' {
        !text.contains('\\')
    } else {
        !text.contains("\\\\") && !text.ends_with('\\')
    };
    has_same_quotes
        && is_free_of_escapes
        && is_plain_in_quotes(node, quote)
        && !text.contains([quote, '\n', char::REPLACEMENT_CHARACTER])
}

#[must_use]
pub fn keeps_code(node: Node<'_>, text: &str) -> bool {
    let mut rest = text;
    pieces(node)
        .into_iter()
        .flat_map(Node::child_nodes)
        .filter(|inner| !inner.is_any(&[Kind::Str, Kind::Dstr]))
        .all(|code| match rest.split_once(code.source()) {
            Some((_, after)) if code.is(Kind::Begin) => {
                rest = after;
                true
            }
            _ => false,
        })
}
