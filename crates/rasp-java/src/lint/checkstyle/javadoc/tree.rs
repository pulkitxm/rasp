use super::scan::{Event, Scanner, Shape};
use crate::lint::File;
use crate::text::span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Root,
    Text,
    Newline,
    NameNewline,
    Asterisk,
    Stars,
    Comment,
    Element(Shape),
    Tag,
    ClosingTag,
    Inline,
    Block,
    Argument,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Node {
    pub kind: Kind,
    pub start: u32,
    pub end: u32,
    pub parent: usize,
    pub last: usize,
    pub in_closed: bool,
    pub in_inline: bool,
}

impl Node {
    pub(crate) const fn is_asterisk(&self) -> bool {
        matches!(self.kind, Kind::Asterisk | Kind::Stars)
    }
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(crate) struct Doc<'s> {
    pub start: u32,
    pub end: u32,
    pub nodes: Vec<Node>,
    pub missing: Vec<u32>,
    source: &'s str,
}

fn offset(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

pub(crate) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

pub(crate) const fn is_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}

struct Builder {
    nodes: Vec<Node>,
    open: Vec<usize>,
}

impl Builder {
    fn add(&mut self, kind: Kind, start: usize, end: usize) -> usize {
        let index = self.nodes.len();
        let parent = self.open.last().copied().unwrap_or(0);
        let outer = self.nodes.get(parent);
        let node = Node {
            kind,
            start: offset(start),
            end: offset(end),
            parent,
            last: index + 1,
            in_closed: outer
                .is_some_and(|outer| outer.in_closed || outer.kind == Kind::Element(Shape::Closed)),
            in_inline: outer.is_some_and(|outer| outer.in_inline || outer.kind == Kind::Inline),
        };
        self.nodes.push(node);
        index
    }

    fn enter(&mut self, kind: Kind, start: usize, end: usize) {
        let index = self.add(kind, start, end);
        self.open.push(index);
    }

    fn top(&self) -> Option<Kind> {
        self.open
            .last()
            .and_then(|top| self.nodes.get(*top))
            .map(|node| node.kind)
    }

    fn leave(&mut self, end: usize) {
        let last = self.nodes.len();
        if let Some(node) = self.open.pop().and_then(|top| self.nodes.get_mut(top)) {
            node.last = last;
            node.end = offset(end);
        }
    }

    fn end_loose(&mut self, end: usize) {
        if self.top() == Some(Kind::Element(Shape::Unclosed)) {
            self.leave(end);
        }
    }
}

impl<'s> Doc<'s> {
    #[expect(
        clippy::indexing_slicing,
        reason = "an index of a node is only made from the nodes of this doc"
    )]
    pub(crate) fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    pub(crate) fn parse(file: &File<'s>, start: u32, end: u32) -> Result<Self, u32> {
        let mut scanner = Scanner::new(file.source, start as usize, end as usize);
        scanner.run().map_err(offset)?;
        let mut builder = Builder {
            nodes: Vec::with_capacity(scanner.items.len() + 1),
            open: Vec::new(),
        };
        builder.enter(Kind::Root, start as usize, end as usize);
        for item in &scanner.items {
            let (start, end) = (item.start, item.end);
            let kind = match item.event {
                Event::Text => Kind::Text,
                Event::Newline => Kind::Newline,
                Event::NameNewline => Kind::NameNewline,
                Event::Asterisk => Kind::Asterisk,
                Event::Stars => Kind::Stars,
                Event::Argument => Kind::Argument,
                Event::Comment => {
                    builder.end_loose(start);
                    Kind::Comment
                }
                Event::Element(shape) => {
                    builder.end_loose(start);
                    builder.enter(Kind::Element(shape), start, end);
                    builder.enter(Kind::Tag, start, end);
                    continue;
                }
                Event::ClosingTag => {
                    builder.end_loose(start);
                    builder.enter(Kind::ClosingTag, start, end);
                    continue;
                }
                Event::TagEnd => {
                    let top = builder.top();
                    builder.leave(end);
                    let single = matches!(
                        builder.top(),
                        Some(Kind::Element(Shape::Void | Shape::Empty))
                    );
                    if single || top == Some(Kind::ClosingTag) {
                        builder.leave(end);
                    }
                    continue;
                }
                Event::Inline => {
                    builder.enter(Kind::Inline, start, end);
                    continue;
                }
                Event::InlineEnd => {
                    builder.end_loose(start);
                    builder.leave(end);
                    continue;
                }
                Event::Block => {
                    while builder.open.len() > 1 {
                        builder.leave(start);
                    }
                    builder.enter(Kind::Block, start, end);
                    continue;
                }
            };
            _ = builder.add(kind, start, end);
        }
        while !builder.open.is_empty() {
            builder.leave(end as usize);
        }
        Ok(Self {
            start,
            end,
            nodes: builder.nodes,
            missing: scanner.missing.iter().map(|at| offset(*at)).collect(),
            source: file.source,
        })
    }

    pub(crate) fn text(&self, node: &Node) -> &'s str {
        span(self.source, node.start, node.end)
    }

    pub(crate) fn between(&self, start: u32, end: u32) -> &'s str {
        self.source
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    pub(crate) fn description(&self) -> usize {
        self.blocks().next().map_or(self.nodes.len(), |(at, _)| at)
    }

    pub(crate) fn blocks(&self) -> impl Iterator<Item = (usize, &Node)> {
        self.children(0)
            .filter(|(_, node)| node.kind == Kind::Block)
    }

    pub(crate) fn children(&self, parent: usize) -> impl Iterator<Item = (usize, &Node)> {
        let last = self.nodes.get(parent).map_or(0, |node| node.last);
        let mut at = parent + 1;
        std::iter::from_fn(move || {
            let index = at;
            if index >= last {
                return None;
            }
            let node = self.nodes.get(index)?;
            at = node.last;
            Some((index, node))
        })
    }

    pub(crate) fn tag(&self, node: &Node) -> &'s str {
        let text = self.text(node);
        let text = text
            .strip_prefix("{@")
            .or_else(|| text.strip_prefix('@'))
            .unwrap_or_default();
        let end = text
            .find(|c: char| !super::scan::is_name(c))
            .unwrap_or(text.len());
        span(text, 0, end)
    }

    pub(crate) fn element(&self, node: &Node) -> &'s str {
        let text = self.text(node);
        let text = text.strip_prefix('<').unwrap_or_default();
        let end = text
            .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.' | ':'))
            .unwrap_or(text.len());
        span(text, 0, end)
    }

    pub(crate) fn is_blank_line(&self, newline: usize) -> bool {
        let start = self.nodes.get(newline).map(|node| node.start);
        self.nodes
            .get(newline.saturating_sub(2)..newline)
            .unwrap_or_default()
            .iter()
            .rev()
            .find(|node| node.kind == Kind::Asterisk)
            .zip(start)
            .and_then(|(asterisk, start)| self.source.get(asterisk.end as usize..start as usize))
            .is_some_and(|text| is_blank(text) && !text.contains(['\n', '\r']))
    }
}
