use std::ops::Range;

use oxc_markdown_parser::ast::{Block, ListItem, Root};

#[derive(Clone, Copy)]
pub enum Container {
    Quote,
    Item(usize),
    Other,
}

#[derive(Clone)]
pub struct MovedTag {
    pub at: usize,
    pub before: String,
    depth: Option<usize>,
}

struct Edit {
    at: usize,
    until: usize,
    before: String,
    depth: Option<usize>,
}

fn is_false_tag(text: &str) -> bool {
    text.strip_prefix('<').is_some_and(|name| {
        !name.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
    })
}

fn prefix_of(before: &str) -> String {
    before.chars().map(|c| if matches!(c, '>' | '\t') { c } else { ' ' }).collect()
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

pub fn join_tag_lines(
    root: &Root<'_>,
    source: &str,
    outside: &[MovedTag],
) -> Option<(String, Vec<MovedTag>)> {
    let mut tags = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        if let Block::HtmlBlock(html) = block
            && html.kind == 7
        {
            let start = html.span.start as usize;
            let text = source[start..].trim_start_matches([' ', '\t']);
            tags.push(source.len() - text.len());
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
                let depth = containers_reached(before_tag, containers);
                lines.push(Edit { at: next, until: tag, before: prefix_of(before_text), depth });
            }
        }
    });
    let mut joined = String::with_capacity(source.len());
    let mut moved = Vec::new();
    let copy = |joined: &mut String, moved: &mut Vec<_>, part: Range<usize>| {
        let known = outside.iter().filter(|tag| part.contains(&tag.at));
        moved.extend(
            known.map(|tag| MovedTag { at: joined.len() + tag.at - part.start, ..tag.clone() }),
        );
        joined.push_str(&source[part]);
    };
    let mut copied = 0;
    for Edit { at, until, before, depth } in lines {
        copy(&mut joined, &mut moved, copied..at);
        joined.push_str(&before);
        moved.push(MovedTag { at: joined.len(), before: source[at..until].to_owned(), depth });
        copied = until;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some((joined, moved))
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
