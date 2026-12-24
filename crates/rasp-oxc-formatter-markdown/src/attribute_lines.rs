use oxc_markdown_parser::ast::{Block, Root};

use crate::tag_lines::visit;

pub fn attribute_lines(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    if !source.contains("{:") {
        return found;
    }
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t', '>']);
        if is_attribute_line(text.trim_end()) {
            found.push(offset + line.len() - text.len());
        }
        offset += line.len();
    }
    found
}

pub fn as_liquid(source: &str, attributes: &[usize]) -> String {
    let mut masked = String::with_capacity(source.len());
    let mut copied = 0;
    for &start in attributes {
        let Some(line) = source[start..].lines().next() else { continue };
        let close = start + line.trim_end().len() - 2;
        masked.push_str(&source[copied..=start]);
        masked.push('%');
        masked.push_str(&source[start + 2..close]);
        masked.push('%');
        copied = close + 1;
    }
    masked.push_str(&source[copied..]);
    masked
}

pub fn liquid_starts(root: &Root<'_>, source: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        if let Block::Liquid(liquid) = block {
            starts.push(liquid.span.start as usize);
        }
    });
    starts
}

fn is_attribute_line(text: &str) -> bool {
    let Some(inner) = text.strip_prefix("{:").and_then(|rest| rest.strip_suffix('}')) else {
        return false;
    };
    let mut escaped = false;
    let one_attribute = inner.chars().all(|c| {
        let open = c != '}' || escaped;
        escaped = c == '\\' && !escaped;
        open
    });
    one_attribute && !escaped && inner.ends_with(|last: char| last.is_ascii())
}
