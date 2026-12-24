use std::ops::Range;

use oxc_markdown_parser::ast::{Block, CodeBlockKind, HeadingKind, ListItem, Root};

use crate::print::opens_or_underlines;

#[derive(Clone, Copy)]
pub enum Container {
    Quote,
    Item(usize),
    Other,
}

struct Edit {
    at: usize,
    until: usize,
    before: String,
    reached: Option<usize>,
}

pub fn is_false_tag(text: &str) -> bool {
    text.strip_prefix('<').is_some_and(|name| {
        !name.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
    })
}

fn prefix_of(before: &str) -> String {
    before.chars().map(|c| if matches!(c, '>' | '\t') { c } else { ' ' }).collect()
}

fn list_below(source: &str, tag: Range<usize>) -> Option<Edit> {
    let line_start = source[..tag.start].rfind('\n').map_or(0, |at| at + 1);
    let before = source[line_start..tag.start].trim_end_matches([' ', '\t']);
    if !before.chars().all(|c| matches!(c, '>' | ' ')) {
        return None;
    }
    let above = source[..line_start].trim_end_matches('\n');
    if above.len() + 1 == line_start
        && above.lines().next_back().is_some_and(|l| !l.trim_matches([' ', '\t', '>']).is_empty())
    {
        return None;
    }
    let mut at = tag.start;
    for line in source[tag].split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t', '>']);
        if at > line_start + before.len() + 3
            && line.len() - text.len() < before.len() + 4
            && opens_or_underlines(text.trim_end())
            && !text.trim_end().bytes().all(|byte| matches!(byte, b'-' | b'='))
        {
            if text.starts_with('<') {
                return None;
            }
            return Some(Edit { at, until: at, before: format!("{before}\n"), reached: None });
        }
        at += line.len();
    }
    None
}

pub fn join_tag_lines(
    root: &Root<'_>,
    source: &str,
    outside: &[(usize, usize)],
) -> Option<(String, Vec<(usize, usize)>)> {
    let mut tags = Vec::new();
    let mut false_tags = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        if let Block::HtmlBlock(html) = block
            && html.kind == 7
        {
            let start = html.span.start as usize;
            let text = source[start..].trim_start_matches([' ', '\t']);
            tags.push(source.len() - text.len());
            if is_false_tag(text) {
                false_tags.push(html.span);
            }
        }
    });
    if tags.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, containers| {
        let Block::Paragraph(paragraph) = block else { return };
        let Some(line_end) = source[paragraph.span.end as usize..].find('\n') else { return };
        let next = paragraph.span.end as usize + line_end + 1;
        let next_end = source[next..].find('\n').map_or(source.len(), |at| next + at);
        if let Some(&tag) = tags.iter().find(|&&tag| (next..next_end).contains(&tag)) {
            let start = paragraph.span.start as usize;
            let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let before_text = &source[line_start..start];
            let before_tag = &source[next..tag];
            let opens_nothing = before_tag.chars().all(|c| matches!(c, ' ' | '\t' | '>'))
                && before_tag.matches('>').count() <= before_text.matches('>').count()
                && !opens_a_quote(before_tag, containers);
            let below = source[next_end..].lines().nth(1).unwrap_or_default().trim();
            let underlines = !below.is_empty()
                && ['-', '='].iter().any(|&mark| below.chars().all(|c| c == mark));
            if opens_nothing && !underlines {
                let reached = containers_reached(before_tag, containers);
                lines.push(Edit { at: next, until: tag, before: prefix_of(before_text), reached });
            }
        }
    });
    if !false_tags.is_empty() {
        let mut texts = Vec::new();
        visit(&root.children, source, &mut Vec::new(), &mut |block, _| match block {
            Block::Paragraph(paragraph) => {
                texts.push((paragraph.span.start as usize, 0));
            }
            Block::Heading(heading) if matches!(heading.kind, HeadingKind::Setext { .. }) => {
                texts.push((heading.span.start as usize, 0));
            }
            Block::CodeBlock(indented) if matches!(indented.kind, CodeBlockKind::Indented) => {
                let start = indented.span.start as usize;
                let code = source[start..].trim_start_matches([' ', '\t']);
                texts.push((source.len() - code.len(), indented.span.end as usize));
            }
            _ => {}
        });
        texts.extend(false_tags.iter().map(|tag| {
            let start = tag.start as usize;
            (source.len() - source[start..].trim_start_matches([' ', '\t']).len(), 0)
        }));
        texts.sort_unstable();
        for tag in &false_tags {
            lines.extend(list_below(source, tag.start as usize..tag.end as usize));
        }
        for tag in false_tags {
            let end = tag.end as usize;
            let next = if source[..end].ends_with('\n') {
                end
            } else {
                let Some(line_end) = source[end..].find('\n') else { continue };
                end + line_end + 1
            };
            let is_indented = source[next..].starts_with("    ");
            let text = source[next..]
                .trim_start_matches(|c| matches!(c, ' ' | '\t') || c == '>' && !is_indented);
            let text = source.len() - text.len();
            let start = tag.start as usize;
            let opens_tag = |line: &str| {
                let text = line.trim_start_matches([' ', '\t', '>']);
                let is_indented = line[..line.len() - text.len()].ends_with("    ");
                !is_indented && text.starts_with('<') && opens_or_underlines(text)
            };
            if source[start..end].lines().skip(1).any(opens_tag) {
                continue;
            }
            let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let before = &source[line_start..start];
            let depth = |prefix: &str| prefix.matches('>').count();
            let Ok(found) = texts.binary_search_by_key(&text, |&(start, _)| start) else {
                continue;
            };
            let end = texts[found].1;
            if depth(&source[next..text]) > depth(before) {
                continue;
            }
            let (mut at, mut text) = (next, text);
            loop {
                let line = source[text..].lines().next().unwrap_or_default();
                let mut before = prefix_of(before);
                if opens_or_underlines(line.trim_end()) {
                    before.push_str(if before.ends_with('>') { "     " } else { "    " });
                }
                lines.push(Edit { at, until: text, before, reached: None });
                at = text + line.len() + 1;
                if at >= end {
                    break;
                }
                text = source.len() - source[at..].trim_start_matches([' ', '\t']).len();
                if source[text..].starts_with('\n') || text >= end {
                    break;
                }
            }
        }
        lines.sort_by_key(|line| line.at);
    }
    let mut joined = String::with_capacity(source.len());
    let mut moved = Vec::new();
    let copy = |joined: &mut String, moved: &mut Vec<_>, part: Range<usize>| {
        let known = outside.iter().filter(|(tag, _)| part.contains(tag));
        moved.extend(known.map(|(tag, depth)| (joined.len() + tag - part.start, *depth)));
        joined.push_str(&source[part]);
    };
    let mut copied = 0;
    for Edit { at, until, before, reached } in lines {
        copy(&mut joined, &mut moved, copied..at);
        joined.push_str(&before);
        if let Some(depth) = reached {
            moved.push((joined.len(), depth));
        }
        copied = until;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some((joined, moved))
}

pub fn outside_lines(
    root: &Root<'_>,
    source: &str,
    tags: &[(usize, usize)],
) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    if tags.is_empty() {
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
            let tag = tags.binary_search_by_key(&at, |tag| tag.0).ok().map(|tag| tags[tag].1);
            let reached = tag.or_else(|| containers_reached(before, containers));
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

fn containers_reached(before: &str, containers: &[Container]) -> Option<usize> {
    let mut column = 0;
    for (depth, container) in containers.iter().enumerate() {
        let rest = &before[column..];
        let spaces = rest.len() - rest.trim_start_matches(' ').len();
        match container {
            Container::Quote if spaces < 4 && rest[spaces..].starts_with('>') => {
                column += spaces + 1;
                column += usize::from(before[column..].starts_with(' '));
            }
            Container::Item(content) if column + spaces >= *content => column = *content,
            Container::Other => return None,
            _ => return (spaces < 4 && spaces == rest.len()).then_some(depth),
        }
    }
    None
}

fn opens_a_quote(before: &str, containers: &[Container]) -> bool {
    let mut column = 0;
    for container in containers {
        let rest = &before[column..];
        let spaces = rest.len() - rest.trim_start_matches(' ').len();
        match container {
            Container::Quote if rest[spaces..].starts_with('>') => {
                column += spaces + 1;
                column += usize::from(before[column..].starts_with(' '));
            }
            Container::Item(content) if column + spaces >= *content => column = *content,
            Container::Other => return false,
            _ => break,
        }
    }
    before[column..].contains('>')
}

fn content_column(item: &ListItem<'_>, source: &str) -> usize {
    let marker = item.marker.start as usize;
    let line = source[..marker].rfind('\n').map_or(0, |at| at + 1);
    item.marker.end as usize - line + usize::from(item.padding)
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
                    containers.push(Container::Item(content_column(item, source)));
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
