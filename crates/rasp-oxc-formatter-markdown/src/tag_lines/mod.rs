use std::ops::Range;

use oxc_allocator::Allocator;

use crate::{
    format::{parse_lines, parse_source},
    parser::{
        ParserReturn, Span,
        ast::{Block, Root},
    },
};

#[cfg(test)]
pub mod before;

#[derive(Clone, Copy)]
pub enum Container {
    Quote,
    Item(usize),
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct TagLine {
    pub start: usize,
    pub tag: usize,
    pub text: usize,
    pub depth: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovedTag<'a> {
    pub at: usize,
    pub before: &'a str,
    pub depth: Option<usize>,
}

fn is_false_tag(text: &str) -> bool {
    text.strip_prefix('<').is_some_and(|name| {
        !name.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
    })
}

pub fn hide_false_tags(root: &Root<'_>, source: &str, mark: char) -> Option<String> {
    let mut hidden = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        let Block::HtmlBlock(html) = block else { return };
        let mut start = html.span.start as usize;
        if html.kind != 7 || !is_false_tag(source[start..].trim_start_matches([' ', '\t'])) {
            return;
        }
        let mut in_code = false;
        for line in html.span.slice(source).split_inclusive('\n') {
            let text = line.trim_start_matches([' ', '\t', '>']);
            in_code ^= text.starts_with("```") || text.starts_with("~~~");
            if !in_code && is_false_tag(text) {
                hidden.push(start + line.len() - text.len());
            }
            start += line.len();
        }
    });
    if hidden.is_empty() {
        return None;
    }
    let mut masked = String::with_capacity(source.len());
    let mut copied = 0;
    for at in hidden {
        masked.push_str(&source[copied..at]);
        masked.push(mark);
        copied = at + 1;
    }
    masked.push_str(&source[copied..]);
    Some(masked)
}

const FOLDS: usize = 16;

struct Joined<'a> {
    text: String,
    outside: Vec<MovedTag<'a>>,
    lines: Vec<(usize, usize)>,
}

type Settled<'a> = (&'a str, Vec<MovedTag<'a>>, ParserReturn<'a>);

pub fn settle_tag_lines<'a>(
    allocator: &'a Allocator,
    mut source: &'a str,
    mut ret: ParserReturn<'a>,
    exact_bytes: usize,
) -> Settled<'a> {
    let mut outside = Vec::new();
    let mut read = 0;
    let mut folds = FOLDS;
    while let Some(joined) = join_tag_lines(&ret.tag_lines, source, &outside) {
        if read >= exact_bytes && folds > 0 {
            if let Some(folded) = fold_tag_lines(allocator, source, &outside) {
                (source, outside, ret) = folded;
                folds -= 1;
                continue;
            }
            folds = 0;
        }
        source = allocator.alloc_str(&joined.text);
        outside = joined.outside;
        read += source.len();
        ret = parse_source(allocator, source);
    }
    (source, outside, ret)
}

fn fold_tag_lines<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    outside: &[MovedTag<'a>],
) -> Option<Settled<'a>> {
    let folding = Allocator::default();
    let found = parse_lines(&folding, source, true).tag_lines;
    let joined = join_tag_lines(&found, source, outside)?;
    let source = allocator.alloc_str(&joined.text);
    let ret = parse_source(allocator, source);
    continue_their_blocks(&ret.root, source, &joined.lines).then_some((source, joined.outside, ret))
}

fn continue_their_blocks(root: &Root<'_>, source: &str, lines: &[(usize, usize)]) -> bool {
    let mut blocks = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        let span = match block {
            Block::Paragraph(paragraph) => paragraph.span,
            Block::Definition(definition) => definition.span,
            _ => return,
        };
        blocks.push((span.start as usize, span.end as usize));
    });
    lines.iter().all(|(text, tag)| {
        blocks.binary_search_by_key(text, |block| block.0).is_ok_and(|at| *tag < blocks[at].1)
    })
}

fn join_tag_lines<'a>(
    lines: &[TagLine],
    source: &'a str,
    outside: &[MovedTag<'a>],
) -> Option<Joined<'a>> {
    let mut joined = String::with_capacity(source.len());
    let mut moved = Vec::with_capacity(outside.len() + lines.len());
    let mut outside = outside.iter().peekable();
    let mut copy = |joined: &mut String, moved: &mut Vec<_>, part: Range<usize>| {
        while let Some(tag) = outside.next_if(|tag| tag.at < part.end) {
            if tag.at >= part.start {
                moved.push(MovedTag { at: joined.len() + tag.at - part.start, ..*tag });
            }
        }
        joined.push_str(&source[part]);
    };
    let mut copied = 0;
    let mut prefix = 0..0;
    let mut text = 0;
    let mut placed = Vec::with_capacity(lines.len());
    for line in lines {
        if prefix.end != line.text {
            prefix = line_start(source, line.text)..line.text;
            text = (joined.len() + line.text).saturating_sub(copied);
        }
        copy(&mut joined, &mut moved, copied..line.start);
        joined.extend(source[prefix.clone()].chars().map(blanked));
        let before = &source[line.start..line.tag];
        moved.push(MovedTag { at: joined.len(), before, depth: line.depth });
        if !joined.ends_with(&source[line.start..line.tag]) || line.tag - line.start != prefix.len()
        {
            placed.push((text, joined.len()));
        }
        copied = line.tag;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some(Joined { text: joined, outside: moved, lines: placed })
}

fn blanked(c: char) -> char {
    if matches!(c, '>' | '\t') { c } else { ' ' }
}

pub fn line_start(source: &str, at: usize) -> usize {
    memchr::memrchr(b'\n', &source.as_bytes()[..at]).map_or(0, |end| end + 1)
}

pub fn outside_lines(root: &Root<'_>, source: &str, tags: &[MovedTag]) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    if tags.iter().all(|tag| tag.depth.is_none()) {
        return lines;
    }
    visit(&root.children, source, &mut Vec::new(), &mut |block, containers| {
        let Block::Paragraph(paragraph) = block else { return };
        let mut outside = None;
        let mut start = paragraph.span.start as usize;
        for line in paragraph.span.slice(source).split_inclusive('\n') {
            let text = line.trim_start_matches([' ', '\t', '>']);
            let before = &line[..line.len() - text.len()];
            let at = start + before.len();
            start += line.len();
            let tag =
                tags.binary_search_by_key(&at, |tag| tag.at).ok().and_then(|tag| tags[tag].depth);
            let reached = tag.or_else(|| containers_reached(before, containers.iter().copied()));
            outside = match (outside, tag) {
                (None, None) => continue,
                (None, Some(depth)) => Some(depth),
                (Some(depth), _) => Some(reached.map_or(depth, |reached| reached.min(depth))),
            };
            lines.extend(outside.map(|depth| (at, depth)));
        }
    });
    lines
}

pub fn containers_reached(
    before: &str,
    containers: impl Iterator<Item = Container>,
) -> Option<usize> {
    let mut column = 0;
    for (depth, container) in containers.enumerate() {
        let rest = &before[column..];
        let spaces = rest.len() - rest.trim_start_matches(' ').len();
        match container {
            Container::Quote if spaces < 4 && rest[spaces..].starts_with('>') => {
                column += spaces + 1;
                column += usize::from(before[column..].starts_with(' '));
            }
            Container::Item(content) if column + spaces >= content => column = content,
            Container::Other => return None,
            _ => return (spaces < 4 && spaces == rest.len()).then_some(depth),
        }
    }
    None
}

pub fn may_join(
    source: &str,
    line: Range<usize>,
    tag: usize,
    quotes: usize,
    containers: impl Iterator<Item = Container>,
) -> bool {
    let before = &source[line.start..tag];
    let below = source[line.end..].lines().nth(1).unwrap_or_default().trim();
    let underlines =
        !below.is_empty() && ['-', '='].iter().any(|&mark| below.chars().all(|c| c == mark));
    before.matches('>').count() <= quotes && !underlines && !opens_a_quote(before, containers)
}

fn opens_a_quote(before: &str, containers: impl Iterator<Item = Container>) -> bool {
    let mut column = 0;
    for container in containers {
        let rest = &before[column..];
        let spaces = rest.len() - rest.trim_start_matches(' ').len();
        match container {
            Container::Quote if rest[spaces..].starts_with('>') => {
                column += spaces + 1;
                column += usize::from(before[column..].starts_with(' '));
            }
            Container::Item(content) if column + spaces >= content => column = content,
            Container::Other => return false,
            _ => break,
        }
    }
    before[column..].contains('>')
}

pub fn content_column(marker: Span, padding: u8, source: &str) -> usize {
    let line = line_start(source, marker.start as usize);
    marker.end as usize - line + usize::from(padding.max(1))
}

pub fn visit<'b, 'a>(
    blocks: &'b [Block<'a>],
    source: &str,
    containers: &mut Vec<Container>,
    on_block: &mut impl FnMut(&'b Block<'a>, &[Container]),
) {
    for block in blocks {
        on_block(block, containers);
        let children = match block {
            Block::Blockquote(quote) => {
                containers.push(Container::Quote);
                &quote.children
            }
            Block::List(list) => {
                for item in &list.children {
                    containers.push(Container::Item(content_column(
                        item.marker,
                        item.padding,
                        source,
                    )));
                    visit(&item.children, source, containers, on_block);
                    containers.pop();
                }
                continue;
            }
            Block::ContainerDirective(directive) => {
                containers.push(Container::Other);
                &directive.children
            }
            Block::FootnoteDefinition(definition) => {
                containers.push(Container::Other);
                &definition.children
            }
            _ => continue,
        };
        visit(children, source, containers, on_block);
        containers.pop();
    }
}
