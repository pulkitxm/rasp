/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
mod blocks;
mod entities;
mod html;
mod inline;
mod link;
mod references;

pub use self::references::{Indents, closes_fence, fence_marker, references};

use self::blocks::{BlockKind, BlockParser, Node};
use super::text::{find_byte, is_space, run_end};
use super::token::{Kind, Stop};

pub(super) struct FencedCode<'a> {
    pub start: String,
    pub end: String,
    pub lines: Vec<std::borrow::Cow<'a, str>>,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone, Copy)]
pub(super) struct Entry<'a> {
    pub position: usize,
    order: isize,
    pub kind: Kind,
    pub text: &'a str,
}

#[derive(Default)]
pub(super) struct Positions<'a> {
    pub entries: Vec<Entry<'a>>,
    pub fences: Vec<FencedCode<'a>>,
}

impl<'a> Positions<'a> {
    pub(super) fn parse(input: &'a str) -> Result<Self, Stop> {
        let document = BlockParser::parse(input);
        if document.too_deep {
            return Err(Stop::Crashed);
        }
        let mut collector = Collector {
            input,
            entries: Vec::new(),
        };
        let mut unwrapped_paragraph_of = None;
        for (index, node) in document.nodes.iter().enumerate().skip(1) {
            if node.removed {
                continue;
            }
            let unwrapped = unwrapped_paragraph_of.take() == Some(node.parent);
            collector.add_node(node, unwrapped)?;
            if matches!(node.kind, BlockKind::Paragraph | BlockKind::Heading) {
                collector.add_code_spans(&document.lines[node.lines.clone()]);
            }
            if matches!(
                node.kind,
                BlockKind::ListItem { .. } | BlockKind::BlockQuote
            ) {
                unwrapped_paragraph_of = Some(index);
            }
        }
        let mut entries = collector.entries;
        entries.sort_unstable_by_key(|entry| (entry.position, entry.order));
        let fences = document
            .fences
            .into_iter()
            .map(|fence| fence.finish(input))
            .collect();
        Ok(Self { entries, fences })
    }
}

struct Collector<'a> {
    input: &'a str,
    entries: Vec<Entry<'a>>,
}

impl<'a> Collector<'a> {
    fn add_node(&mut self, node: &Node, unwrapped: bool) -> Result<(), Stop> {
        let start = node.start.ok_or(Stop::Crashed)?;
        let end = node.end;
        match node.kind {
            BlockKind::Unsupported => return Err(Stop::Rejected),
            BlockKind::Heading => {
                self.open(start, Kind::HeaderOpen, "");
                self.close(end, Kind::HeaderClose, "");
            }
            BlockKind::Paragraph if !unwrapped => {
                self.open(start, Kind::ParagraphOpen, "");
                self.close(end, Kind::ParagraphClose, "");
            }
            BlockKind::List { .. } => {
                self.open(start, Kind::ListOpen, "");
                self.close(end, Kind::ListClose, "");
            }
            BlockKind::ListItem { marker_indent, .. } => {
                let start = start + marker_indent;
                let marker = self.list_marker(start).ok_or(Stop::Crashed)?;
                self.open(start, Kind::ListItemOpen, marker);
                self.close(end, Kind::ListItemClose, "");
            }
            BlockKind::BlockQuote => {
                let start = find_byte(self.input.as_bytes(), start, b'>').ok_or(Stop::Crashed)?;
                let space = self.input[start + 1..].starts_with(' ');
                let marker = &self.input[start..start + 1 + usize::from(space)];
                self.open(start, Kind::MarkdownBlockQuoteOpen, marker);
                self.close(end, Kind::MarkdownBlockQuoteClose, "");
            }
            BlockKind::FencedCode { index, indent } => {
                let start = start + indent;
                let text = self.input.get(start..end).ok_or(Stop::Crashed)?;
                self.open(start, Kind::FencedCode(index), text);
            }
            BlockKind::Table { .. } => {
                self.open(start, Kind::MarkdownTable, &self.input[start..end]);
            }
            BlockKind::Paragraph | BlockKind::Html { .. } | BlockKind::Document => {}
        }
        Ok(())
    }

    fn list_marker(&self, start: usize) -> Option<&'a str> {
        let bytes = self.input.as_bytes();
        let end = match bytes.get(start)? {
            b'-' | b'+' | b'*' => start + 1,
            _ => {
                let end = run_end(bytes, start, |byte| byte.is_ascii_digit());
                matches!(bytes.get(end)?, b'.' | b')' if end > start).then_some(end + 1)?
            }
        };
        match bytes.get(end) {
            None => Some(&self.input[start..end]),
            Some(&byte) if is_space(byte) => Some(&self.input[start..=end]),
            Some(_) => None,
        }
    }

    fn add_code_spans(&mut self, lines: &[blocks::Line]) {
        inline::code_spans(self.input, lines, |start, end, ticks| {
            self.open(
                start,
                Kind::CodeSpanStart,
                &self.input[start..start + ticks],
            );
            self.close(
                end - ticks,
                Kind::CodeSpanEnd,
                &self.input[end - ticks..end],
            );
        });
    }

    fn open(&mut self, position: usize, kind: Kind, text: &'a str) {
        let order = self.entries.len().cast_signed();
        self.entries.push(Entry {
            position,
            order,
            kind,
            text,
        });
    }

    fn close(&mut self, position: usize, kind: Kind, text: &'a str) {
        let order = -self.entries.len().cast_signed();
        self.entries.push(Entry {
            position,
            order,
            kind,
            text,
        });
    }
}
