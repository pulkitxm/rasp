use crate::parser::pos::Span;
use crate::{
    parser::block::{build, cursor::Cursor, probe::Start, refdef},
    tag_lines::{Container, TagLine, containers_reached, content_column, line_start, may_join},
};

use super::{
    Engine,
    state::{Leaf, OpenContainer},
};

const READS_PER_BYTE: usize = 16;

#[derive(Default)]
pub struct TagLines {
    pub lines: Vec<TagLine>,
    pub(super) folds: bool,
    paragraph: Option<ParagraphStart>,
    definitions: (u32, usize),
    read: usize,
}

#[derive(Clone, Copy)]
struct ParagraphStart {
    opened: u32,
    text: usize,
    quotes: usize,
}

impl TagLines {
    pub(super) fn new(folds: bool) -> Self {
        Self { folds, ..Self::default() }
    }
}

impl<'s> Engine<'s> {
    pub(super) fn folded_tag_line(&mut self, cur: Cursor<'s>) -> Option<Cursor<'s>> {
        if !matches!(self.leaf, Some(Leaf::Paragraph { .. })) {
            return None;
        }
        let tag = self.tag_below(cur)?;
        (self.notes_tag_line(tag.offset()) && self.tags.folds).then_some(tag)
    }

    pub(super) fn notes_tag_line(&mut self, tag: u32) -> bool {
        let tag = tag as usize;
        let Some(paragraph) = self.paragraph_start() else { return false };
        let start = line_start(self.source, tag);
        let before = &self.source[start..tag];
        let end = self.source[tag..].find('\n').map_or(self.source.len(), |at| tag + at);
        if !may_join(self.source, start..end, tag, paragraph.quotes, self.open_containers()) {
            return false;
        }
        if self.tags.lines.last().is_none_or(|last| last.tag < tag) {
            let depth = containers_reached(before, self.open_containers());
            self.tags.lines.push(TagLine { start, tag, text: paragraph.text, depth });
        }
        true
    }

    fn tag_below(&self, mut cur: Cursor<'s>) -> Option<Cursor<'s>> {
        if !cur.tail().trim_start_matches([' ', '\t', '>']).starts_with('<') {
            return None;
        }
        loop {
            cur = cur.flow_start()?;
            if !cur.tail().starts_with('>') {
                break;
            }
            cur.bump(1);
            cur.eat_one_space();
        }
        matches!(self.probe(cur.tail(), false), Some(Start::Html { kind: 7 })).then_some(cur)
    }

    fn paragraph_start(&mut self) -> Option<ParagraphStart> {
        let Some(Leaf::Paragraph { segments, .. }) = &self.leaf else { return None };
        let opened = segments.first()?.seg.span.start;
        if let Some(known) = self.tags.paragraph.filter(|known| known.opened == opened) {
            return Some(known);
        }
        let read = Some(self.tags.definitions)
            .filter(|(start, lines)| *start == opened && *lines < segments.len())
            .map_or(0, |(_, lines)| lines);
        let length = segments.last()?.seg.span.end - segments.get(read)?.seg.span.start;
        self.tags.read += length as usize;
        let reads_definitions =
            !self.tags.folds || self.tags.read <= self.source.len() * READS_PER_BYTE;
        let refdef::Text { first, multiline, settled, definition_lines } =
            refdef::text(self.source, segments, read, reads_definitions)?;
        self.tags.definitions = (opened, definition_lines);
        let skipped = self.checkbox_before(first, multiline).unwrap_or(0);
        let text = first.start as usize + skipped;
        let before = &self.source[line_start(self.source, text)..text];
        let found = ParagraphStart { opened, text, quotes: before.matches('>').count() };
        self.tags.paragraph = settled.then_some(found);
        Some(found)
    }

    fn checkbox_before(&self, first: Span, multiline: bool) -> Option<usize> {
        let Some(OpenContainer::Item { children, .. }) = self.stack.last() else { return None };
        let before =
            build::definitions_from_the_start(&self.blanks.loosening, children, Some(first.start))?;
        if before < children.len() {
            return None;
        }
        let (_, skipped) = build::checkbox(first.slice(self.source), multiline)?;
        Some(skipped)
    }

    fn open_containers(&self) -> impl Iterator<Item = Container> {
        (0..self.stack.len()).filter_map(|index| match self.stack.get(index)? {
            OpenContainer::Quote { .. } => Some(Container::Quote),
            OpenContainer::Item { marker, padding, .. } => {
                Some(Container::Item(content_column(*marker, *padding, self.source)))
            }
            OpenContainer::Footnote { .. } | OpenContainer::Directive { .. } => {
                Some(Container::Other)
            }
            OpenContainer::List { .. } => None,
        })
    }
}
