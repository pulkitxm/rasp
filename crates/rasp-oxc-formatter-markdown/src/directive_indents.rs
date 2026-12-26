use std::ops::Range;

use oxc_markdown_parser::ast::{Block, Root};

use crate::tag_lines::{Container, visit};

const LINES_ABOVE: usize = 50;

pub fn without_directive_indents(root: &Root<'_>, source: &str) -> Option<String> {
    let mut indents: Vec<Range<usize>> = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, containers| {
        let Block::ContainerDirective(directive) = block else { return };
        let end = directive.opening.start as usize;
        let line = source[..end].rfind('\n').map_or(0, |at| at + 1);
        let item = containers.iter().rposition(|around| matches!(around, Container::Item(_)));
        let outside = &containers[..item.unwrap_or_default()];
        if outside.iter().any(|around| matches!(around, Container::Other))
            || containers.iter().any(|around| matches!(around, Container::Quote))
        {
            return;
        }
        let column = item.and_then(|item| match containers[item] {
            Container::Item(column) => Some(column),
            Container::Quote | Container::Other => None,
        });
        let start = line + column.unwrap_or_default();
        let is_indent = source.get(start..end).is_some_and(|indent| {
            (1..4).contains(&indent.len())
                && indent.bytes().all(|byte| byte == b' ')
                && !belongs_to_a_tag_or_definition(source, line, end - line)
        });
        if is_indent {
            indents.push(start..end);
            indents.extend(body_indents(source, end, column.unwrap_or_default(), end - start));
        }
    });
    if indents.is_empty() {
        return None;
    }
    let mut moved = String::with_capacity(source.len());
    let mut copied = 0;
    for indent in indents {
        moved.push_str(&source[copied..indent.start]);
        copied = indent.end;
    }
    moved.push_str(&source[copied..]);
    Some(moved)
}

fn belongs_to_a_tag_or_definition(source: &str, line: usize, indent: usize) -> bool {
    source[..line]
        .lines()
        .rev()
        .take(LINES_ABOVE)
        .find(|line| {
            let text = line.trim_start_matches(' ');
            !text.trim().is_empty() && line.len() - text.len() < indent
        })
        .is_some_and(|line| {
            let text = line.trim();
            (text.starts_with('{') && text.ends_with('}'))
                || text.strip_prefix(':').is_some_and(|text| text.starts_with([' ', '\t']))
        })
}

fn body_indents(source: &str, opening: usize, column: usize, width: usize) -> Vec<Range<usize>> {
    let mut indents = Vec::new();
    let mut is_even = true;
    let mut lines = source[opening..].split_inclusive('\n');
    let mut start = opening + lines.next().map_or(0, str::len);
    for line in lines {
        let text = line.trim_start_matches(' ');
        let indent = start + column..start + column + width;
        let is_indented = line.len() - text.len() >= column + width;
        if text.starts_with(":::") {
            if !is_even {
                indents.clear();
            }
            if is_indented && text.trim().trim_matches(':').is_empty() {
                indents.push(indent);
            }
            return indents;
        }
        if !text.trim().is_empty() {
            is_even = is_even && is_indented;
            indents.push(indent);
        }
        start += line.len();
    }
    if is_even { indents } else { Vec::new() }
}
