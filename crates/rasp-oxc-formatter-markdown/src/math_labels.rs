use std::ops::Range;

use oxc_markdown_parser::ast::{Block, MathBlock, Root};

use crate::tag_lines::visit;

pub fn math_labels(source: &str) -> Vec<Range<usize>> {
    let mut labels = Vec::new();
    if !source.contains("$$ {") && !source.contains("$$ (") {
        return labels;
    }
    let mut start = 0;
    let mut in_math = false;
    let mut code = None;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t', '>']);
        let at = start + line.len() - text.len() + 2;
        start += line.len();
        let text = text.trim_end();
        if let Some(fence) = code {
            if is_code_end(text, fence) {
                code = None;
            }
        } else if !in_math && (text.starts_with("```") || text.starts_with("~~~")) {
            code = Some(code_fence(text));
        } else if text == "$$" {
            in_math = !in_math;
        } else if in_math && let Some(label) = math_label(text) {
            labels.push(at..at + label.len());
            in_math = false;
        }
    }
    labels
}

pub fn without_labels(source: &str, labels: &[Range<usize>]) -> String {
    let mut masked = source.to_owned();
    for label in labels {
        masked.replace_range(label.clone(), &" ".repeat(label.len()));
    }
    masked
}

pub fn close_math(root: &Root<'_>, source: &str, labels: &[Range<usize>]) -> bool {
    let mut closed = 0;
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        if let Block::MathBlock(math) = block
            && has_last_line(math, source)
        {
            let end = math.span.start as usize + math.span.slice(source).trim_end().len();
            closed += usize::from(labels.binary_search_by_key(&end, |label| label.start).is_ok());
        }
    });
    closed == labels.len()
}

pub fn has_last_line(math: &MathBlock<'_>, source: &str) -> bool {
    let text = math.span.slice(source).trim_end();
    let Some(line) = text.rfind('\n') else { return false };
    let line = math.span.start as usize + line;
    math.lines.last().is_none_or(|last| last.span.end as usize <= line)
}

pub fn math_label(line: &str) -> Option<&str> {
    let rest = line.trim_end().strip_prefix("$$")?;
    let label = rest.trim_start();
    let ends = [('{', '}'), ('(', ')')];
    let is_label =
        ends.iter().any(|(open, close)| label.starts_with(*open) && label.ends_with(*close));
    (is_label && label.len() < rest.len() && !label.contains('$')).then_some(rest)
}

fn code_fence(text: &str) -> (char, usize) {
    let marker = if text.starts_with('~') { '~' } else { '`' };
    (marker, text.len() - text.trim_start_matches(marker).len())
}

fn is_code_end(text: &str, (marker, len): (char, usize)) -> bool {
    text.len() >= len && text.chars().all(|c| c == marker)
}
