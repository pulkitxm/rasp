use super::super::super::super::javadoc::{Doc, Kind, Node, is_blank, is_space};
use std::collections::HashSet;

pub fn argument<'s>(doc: &Doc<'s>, block: usize) -> Option<&'s str> {
    let mut inside = doc.children(block);
    inside
        .find(|(_, node)| node.kind == Kind::Argument)
        .map(|(_, node)| doc.text(node))
}

pub fn content<'s>(doc: &Doc<'s>, block: usize) -> &'s str {
    let mut texts = doc.children(block).map(|(_, node)| match node.kind {
        Kind::Text => doc.text(node).trim(),
        Kind::Inline => "JAVADOC_INLINE_TAG",
        Kind::Element(_) => "HTML_ELEMENT",
        Kind::Comment => "HTML_COMMENT",
        _ => "",
    });
    texts.find(|text| !text.is_empty()).unwrap_or_default()
}

pub fn written<'s>(doc: &Doc<'s>, block: usize) -> &'s str {
    let children = doc.children(block).filter(|(_, node)| match node.kind {
        Kind::Newline | Kind::NameNewline | Kind::Asterisk | Kind::Stars => false,
        Kind::Text => !is_blank(doc.text(node)),
        _ => true,
    });
    let node = &doc.nodes[block];
    let start = node.start + 1 + u32::try_from(doc.tag(node).len()).unwrap_or(0);
    let end = children.last().map_or(start, |(_, last)| last.end);
    doc.between(start, end).trim_start_matches(is_space)
}

pub fn is_inline(doc: &Doc<'_>, node: &Node, name: &str) -> bool {
    node.kind == Kind::Inline && doc.tag(node) == name
}

pub struct Names<'s> {
    names: HashSet<&'s str>,
    types: HashSet<&'s str>,
}

impl<'s> Names<'s> {
    pub fn new(names: impl Iterator<Item = &'s str>, types: impl Iterator<Item = &'s str>) -> Self {
        Self {
            names: names.collect(),
            types: types.collect(),
        }
    }

    pub fn take(&mut self, argument: &str) -> bool {
        argument
            .strip_prefix('<')
            .and_then(|name| name.strip_suffix('>'))
            .map_or_else(
                || self.names.remove(argument),
                |name| self.types.remove(name),
            )
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub fn has_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }
}
