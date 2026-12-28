use crate::parser::ast::{Block, Inline, Root};

use crate::tag_lines::visit;

pub fn attribute_lines(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    if !source.contains('{') {
        return found;
    }
    let mut offset = 0;
    let mut lines = source.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let text = without_prefix(line);
        if is_attribute_line(text.trim_end())
            && !lines
                .peek()
                .is_some_and(|next| starts_a_list_only_below_a_block(without_prefix(next)))
        {
            found.push(offset + line.len() - text.len());
        }
        offset += line.len();
    }
    found
}

pub fn as_liquid(source: &str, attributes: &[usize]) -> String {
    let tags_close = source.matches("{%").count() == source.matches("%}").count();
    let (open, shut) = if tags_close { ('%', '%') } else { ('{', '}') };
    let mut masked = String::with_capacity(source.len());
    let mut copied = 0;
    for &start in attributes {
        let Some(line) = source[start..].lines().next() else { continue };
        let close = start + line.trim_end().len() - 2;
        masked.push_str(&source[copied..=start]);
        masked.push(open);
        masked.push_str(&source[start + 2..close]);
        masked.push(shut);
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

pub fn keep_blocks_whole(attributes: &mut Vec<usize>, root: &Root<'_>, source: &str) {
    let mut whole = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| match block {
        Block::Heading(heading) => whole.push(heading.span),
        Block::Paragraph(paragraph) => whole.extend(
            paragraph
                .children
                .iter()
                .filter(|inline| {
                    !matches!(inline, Inline::Text(_) | Inline::SoftBreak(_) | Inline::HardBreak(_))
                })
                .map(Inline::span),
        ),
        _ => {}
    });
    attributes.retain(|&start| {
        let next = whole.partition_point(|span| span.start as usize <= start);
        next == 0 || whole[next - 1].end as usize <= start
    });
}

pub fn ends_in_attribute_line(source: &str) -> bool {
    source
        .lines()
        .next_back()
        .is_some_and(|line| is_attribute_line(without_prefix(line).trim_end()))
}

pub fn starts_with_attribute_line(source: &str) -> bool {
    source.lines().next().is_some_and(|line| is_attribute_line(line.trim()))
}

fn without_prefix(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>'])
}

fn starts_a_list_only_below_a_block(line: &str) -> bool {
    let text = line.trim_end();
    let marker = text.split([' ', '\t']).next().unwrap_or(text);
    matches!(text, "-" | "+" | "*")
        || (marker != "1)"
            && marker.strip_suffix(')').is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            }))
}

pub fn is_attribute_line(text: &str) -> bool {
    is_kramdown_line(text) || is_attribute_list(text)
}

pub fn is_attribute_list(text: &str) -> bool {
    let Some(inner) = text.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else {
        return false;
    };
    if !inner.starts_with(|c: char| c.is_ascii()) || !inner.ends_with(|c: char| c.is_ascii()) {
        return false;
    }
    let mut rest = inner.trim_matches([' ', '\t']);
    let mut found = false;
    while !rest.is_empty() {
        let Some(end) = attribute_len(rest) else { return false };
        let next = rest[end..].trim_start_matches([' ', '\t']);
        if next.len() == rest.len() - end && !next.is_empty() && !next.starts_with(['.', '#']) {
            return false;
        }
        rest = next;
        found = true;
    }
    found
}

fn attribute_len(text: &str) -> Option<usize> {
    if text.starts_with(['.', '#']) {
        return Some(1 + name_len(&text[1..])).filter(|&len| len > 1);
    }
    let start = Some(name_len(text)).filter(|&len| len > 0)? + 1;
    let value = text[start - 1..].strip_prefix('=')?;
    let len = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].find(quote)? + 2,
        _ => value.find([' ', '\t']).unwrap_or(value.len()),
    };
    (len > 0 && !value[..len].contains(['{', '}'])).then_some(start + len)
}

fn name_len(text: &str) -> usize {
    text.find(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | ':')).unwrap_or(text.len())
}

fn is_kramdown_line(text: &str) -> bool {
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
