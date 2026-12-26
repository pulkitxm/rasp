use std::collections::BTreeMap;

use oxc_markdown_parser::ast::Block;

use crate::context::MarkdownFormatContext;

pub fn tag_data_end(
    blocks: &[Block<'_>],
    index: usize,
    ctx: &MarkdownFormatContext<'_>,
) -> Option<usize> {
    let Block::Liquid(tag) = &blocks[index] else { return None };
    let source = ctx.source_text().as_str();
    let (head, body) = source[tag.span.start as usize..].split_once('\n')?;
    let name = tag_name(head)?;
    let mut lines = body.lines().filter(|line| !line.trim().is_empty());
    let named = value_of(lines.next()?)?.0;
    let flat = is_identifier(named)
        && lines.next().and_then(value_of).is_some_and(|(key, _)| is_identifier(key));
    let start = tag.span.start as usize + head.len() + 1;
    let ends = ctx.liquid_ends().get(name)?;
    let end = *ends.get(ends.partition_point(|&end| end < start))?;
    let last = (index..blocks.len()).find(|&at| blocks[at].span().end as usize > end)?;
    (flat || is_nested_data(&source[start..end])).then_some(last)
}

pub fn liquid_ends(source: &str) -> BTreeMap<&str, Vec<usize>> {
    let mut ends: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    if !source.contains("{%") {
        return ends;
    }
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        if let Some(name) = tag_name(line).and_then(|name| name.strip_prefix("end")) {
            ends.entry(name).or_default().push(start + line.len() - without_prefix(line).len());
        }
        start += line.len();
    }
    ends
}

fn tag_name(line: &str) -> Option<&str> {
    let tag = without_prefix(line).trim_end().strip_prefix("{%")?.strip_suffix("%}")?;
    let inner = tag.trim_start_matches('-').trim_start();
    let name = inner.split([' ', '\t', '-']).next()?;
    let alone = !tag.contains("%}");
    (alone && name.starts_with(|c: char| c.is_ascii_alphabetic())).then_some(name)
}

fn without_prefix(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>'])
}

fn is_nested_data(body: &str) -> bool {
    let mut lines = body.lines().filter(|line| !line.trim().is_empty()).peekable();
    while let Some(line) = lines.next() {
        let Some(next) = lines.peek() else { return false };
        let nested = indent(next) > indent(line)
            && match value_of(line) {
                Some((_, "")) => value_of(next).is_some(),
                Some((_, value)) => value.starts_with(['|', '>']) && value.len() < 4,
                None => false,
            };
        if nested {
            return true;
        }
    }
    false
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_identifier(key: &str) -> bool {
    key.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn value_of(line: &str) -> Option<(&str, &str)> {
    let entry = without_prefix(line).trim_end();
    let entry = entry.strip_prefix("- ").map_or(entry, str::trim_start);
    let quoted = entry.chars().next().filter(|c| matches!(c, '"' | '\''));
    let (key, value) = match quoted {
        Some(quote) => {
            let (key, rest) = entry[1..].split_once(quote)?;
            (key, rest.strip_prefix(':')?)
        }
        None => entry.split_once(':')?,
    };
    let plain = quoted.is_some()
        || key.starts_with(|c: char| c.is_alphanumeric() || c == '_')
            && !key.contains(['`', '*', '[', '<', '{']);
    (plain && (value.is_empty() || value.starts_with([' ', '\t']))).then(|| (key, value.trim()))
}
