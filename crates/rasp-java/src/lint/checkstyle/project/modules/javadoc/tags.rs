use super::super::super::super::javadoc::{Doc, Kind, Node, is_blank, is_space};
use std::collections::HashSet;

pub(super) fn argument<'s>(doc: &Doc<'s>, block: usize) -> Option<&'s str> {
    let mut inside = doc.children(block);
    inside
        .find(|(_, node)| node.kind == Kind::Argument)
        .map(|(_, node)| doc.text(node))
}

pub(super) fn content<'s>(doc: &Doc<'s>, block: usize) -> &'s str {
    let mut texts = doc.children(block).map(|(_, node)| match node.kind {
        Kind::Text => doc.text(node).trim(),
        Kind::Inline => "JAVADOC_INLINE_TAG",
        Kind::Element(_) => "HTML_ELEMENT",
        Kind::Comment => "HTML_COMMENT",
        _ => "",
    });
    texts.find(|text| !text.is_empty()).unwrap_or_default()
}

pub(super) fn written(doc: &Doc<'_>, block: usize) -> String {
    let node = doc.node(block);
    let start = node.start + 1 + u32::try_from(doc.tag(node).len()).unwrap_or(0);
    let end = written_end(doc, block, start);
    let nodes = &doc.nodes.get(block + 1..node.last).unwrap_or_default();
    let mut text = String::new();
    let mut from = start;
    for star in nodes.iter().filter(|node| node.is_asterisk()) {
        if star.end > end || star.end <= from {
            continue;
        }
        let line = doc.between(from, star.end);
        let before = line.trim_end_matches('*');
        let kept = before.trim_end_matches(|c| is_space(c) && !matches!(c, '\n' | '\r'));
        text.push_str(kept);
        text.push_str(line.strip_prefix(before).unwrap_or_default());
        from = star.end;
    }
    text.push_str(doc.between(from, end));
    text.trim_start_matches(is_space).to_owned()
}

fn written_end(doc: &Doc<'_>, block: usize, start: u32) -> u32 {
    let last = doc.node(block).last;
    let mut end = start;
    let mut seen = start;
    let mut index = block + 1;
    while index < last {
        let node = doc.node(index);
        let gap = doc.between(seen, node.start.max(seen));
        let gap = gap.trim_end_matches(is_space).len();
        if gap > 0 {
            end = seen + u32::try_from(gap).unwrap_or(0);
        }
        if matches!(node.kind, Kind::Element(_)) {
            seen = seen.max(node.start);
            index += 1;
            continue;
        }
        let is_content = match node.kind {
            Kind::Newline | Kind::NameNewline | Kind::Asterisk | Kind::Stars => false,
            Kind::Text => !is_blank(doc.text(node)),
            _ => true,
        };
        if is_content {
            end = node.end;
        }
        seen = seen.max(node.end);
        index = node.last;
    }
    let gap = doc.between(seen, doc.node(block).end.max(seen));
    let gap = gap.trim_end_matches(is_space).len();
    if gap > 0 {
        seen + u32::try_from(gap).unwrap_or(0)
    } else {
        end
    }
}

pub(super) fn is_inline(doc: &Doc<'_>, node: &Node, name: &str) -> bool {
    node.kind == Kind::Inline && doc.tag(node) == name
}

pub(super) struct Names<'s> {
    names: HashSet<&'s str>,
    types: HashSet<&'s str>,
}

impl<'s> Names<'s> {
    pub(super) fn new(
        names: impl Iterator<Item = &'s str>,
        types: impl Iterator<Item = &'s str>,
    ) -> Self {
        Self {
            names: names.collect(),
            types: types.collect(),
        }
    }

    pub(super) fn take(&mut self, argument: &str) -> bool {
        argument
            .strip_prefix('<')
            .and_then(|name| name.strip_suffix('>'))
            .map_or_else(
                || self.names.remove(argument),
                |name| self.types.remove(name),
            )
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(super) fn has_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }
}
