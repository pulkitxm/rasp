use crate::ast::{LocKey, Node};
use crate::kind::Kind;
use crate::parse::parse;
use crate::source::{Range, RubyStr, Source, is_space};

crate::regexes! {
    ESCAPE_TAIL = r"(?<!\\)(?:\\\\)*(\\(?:(?:[MC]-|c)\\)*(?:u\{[\da-f\x20]*|u[\da-f]{0,4}|x[\da-f]{0,2}|[0-7]{0,3}|[MC]-?|c)?)\z", "i";
}

fn escape_start(text: &[char]) -> Option<usize> {
    if !text.contains(&'\\') {
        return None;
    }
    let text: String = text.iter().collect();
    let start = ESCAPE_TAIL.captures(&text)?.get(1)?.start();
    Some(text[..start].char_len())
}

fn content_length(node: Node<'_>) -> usize {
    node.loc_end()
        .map_or(node.end_pos(), Range::begin_pos)
        .saturating_sub(node.begin_pos())
}

fn space_before_word(text: &[char], limit: usize) -> Option<usize> {
    let words = text.get(1..)?;
    let count = limit.min(words.len());
    (0..count)
        .rev()
        .find(|&at| is_space(text[at]) && !is_space(words[at]))
}

fn size_before_space_run(text: &[char], size: usize) -> usize {
    if size == 0 || !text.get(size).is_some_and(|&c| is_space(c)) {
        return size;
    }
    text[..size]
        .iter()
        .rposition(|&c| !is_space(c))
        .unwrap_or(size)
}

fn size_at_limit(range: Range<'_>, text: &[char], max: usize) -> Option<usize> {
    let cut = (text.len() + max).checked_sub(range.last_column() + 3)?;
    let cut = size_before_space_run(text, cut.min(text.len()));
    Some(escape_start(&text[..cut]).unwrap_or(cut))
}

fn preferred_size(node: Node<'_>, text: &[char], max: usize) -> Option<usize> {
    let largest = max.saturating_sub(3 + node.column()).min(text.len());
    let limit = content_length(node).saturating_sub(1);
    let mut space = space_before_word(text, largest);
    if space.is_some_and(|at| at + 1 > limit) {
        space = space_before_word(text, limit);
    }
    if let Some(space) = space {
        return Some(escape_start(&text[..=space]).unwrap_or(space + 1));
    }
    escape_start(&text[..largest]).or_else(|| size_at_limit(node.range(), text, max))
}

fn starts_after_quote(node: Node<'_>) -> bool {
    node.loc_begin().is_some()
        || node
            .parent()
            .filter(|parent| parent.is(Kind::Dstr))
            .and_then(Node::loc_begin)
            .is_some_and(|quote| quote.end_pos() == node.begin_pos())
}

pub fn break_position(node: Node<'_>, buffer: &Source, max: usize) -> Option<usize> {
    let range = node.range();
    if range.last_column() < max {
        return None;
    }
    let text: Vec<char> = node.source().chars().collect();
    let content = node
        .loc_begin()
        .map_or(0, |quote| quote.end_pos() - range.begin_pos());
    let mut size = preferred_size(node, &text, max)?;
    let left = buffer.slice(range.begin_pos() + content, range.begin_pos() + size);
    if size > content && starts_after_quote(node) && left.strip_ws().is_empty() {
        size = size_at_limit(range, &text, max)?;
    }
    let has_rest = text
        .get(size..content_length(node))
        .is_some_and(|rest| rest.iter().any(|&c| !is_space(c) && c != '\0'));
    (size > content && has_rest).then(|| range.begin_pos() + size)
}

pub fn interpolation_break(node: Node<'_>, max: usize) -> Option<usize> {
    let quote = node.loc_begin();
    node.child_nodes()
        .filter(|child| child.is(Kind::Begin))
        .map(Node::range)
        .find(|range| {
            range.column() < max
                && range.last_column() >= max
                && !quote.is_some_and(|quote| {
                    range
                        .src
                        .slice(quote.end_pos(), range.begin_pos())
                        .strip_ws()
                        .is_empty()
                })
        })
        .map(Range::begin_pos)
}

pub fn delimiter<'a>(node: Node<'a>) -> Option<&'a str> {
    node.loc_begin()
        .or_else(|| {
            node.parent()
                .filter(|parent| parent.is(Kind::Dstr))?
                .loc_begin()
        })
        .map(Range::source)
        .filter(|quote| matches!(*quote, "'" | "\""))
}

pub fn following_breaks(
    node: Node<'_>,
    first: usize,
    delimiter: &str,
    max: usize,
    ruby: u16,
) -> Vec<usize> {
    let mut breaks = vec![first];
    if node.loc(LocKey::End).is_none() {
        return breaks;
    }
    let mut position = first;
    while let Some(next) = next_break(node, position, delimiter, max, ruby) {
        position = next;
        breaks.push(position);
    }
    breaks
}

fn next_break(
    node: Node<'_>,
    position: usize,
    delimiter: &str,
    max: usize,
    ruby: u16,
) -> Option<usize> {
    let rest = node.range().with_begin(position).source();
    let source = Source::new("(string)", format!("{delimiter}{rest}"));
    let parsed = parse(&source, ruby);
    let root = parsed.tree.root().filter(|root| root.is(Kind::Str))?;
    let next = break_position(root, node.src(), max)?;
    Some(position + next - 1)
}
