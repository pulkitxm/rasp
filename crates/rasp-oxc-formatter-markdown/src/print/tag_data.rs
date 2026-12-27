use std::collections::BTreeMap;

use crate::parser::ast::Block;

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
    if !flat && !has_nested_data(ctx.nested_data(), start, end) {
        return None;
    }
    let last = index + blocks[index..].partition_point(|block| block.span().end as usize <= end);
    (last < blocks.len()).then_some(last)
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

fn has_nested_data(nested: &[(usize, usize)], start: usize, end: usize) -> bool {
    let first = nested.partition_point(|&(line, _)| line < start);
    nested.get(first).is_some_and(|&(_, below)| below < end)
}

pub fn nested_data(source: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut above: Option<(usize, &str)> = None;
    let mut start = 0;
    for piece in source.split_inclusive('\n') {
        let at = start;
        start += piece.len();
        let line = piece.lines().next().unwrap_or_default();
        if line.trim().is_empty() {
            continue;
        }
        if let Some((above_at, above)) = above
            && nests(above, line)
        {
            found.push((above_at, at + indent(line)));
        }
        above = Some((at, line));
    }
    found
}

fn nests(line: &str, next: &str) -> bool {
    indent(next) > indent(line)
        && match value_of(line) {
            Some((_, "")) => value_of(next).is_some(),
            Some((_, value)) => value.starts_with(['|', '>']) && value.len() < 4,
            None => false,
        }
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

#[cfg(test)]
mod tests {
    use super::{has_nested_data, nested_data, nests, without_prefix};
    use crate::generate::Rng;

    fn nests_somewhere(body: &str) -> bool {
        let lines: Vec<&str> = body.lines().filter(|line| !line.trim().is_empty()).collect();
        lines.array_windows().any(|[line, next]| nests(line, next))
    }

    #[test]
    fn nested_data_is_found_in_every_part_of_a_file() {
        const PARTS: &[&str] = &[
            "",
            " ",
            "  ",
            "\t",
            "> ",
            "a:\n",
            "a: b\n",
            "a: |\n",
            "- a:\r\n",
            "\"a\":\n",
            "b\n",
            "{% enda %}\n",
            "{% enda %}\n",
            "\n",
            "\u{3000}\n",
            "\u{e9}:\n",
        ];
        let mut random = Rng::new(1);
        let mut found = 0;
        for _ in 0..20_000 {
            let text: String = (0..random.below(16)).map(|_| random.pick(PARTS)).collect();
            let nested = nested_data(&text);
            let starts = text.match_indices('\n').map(|(at, _)| at + 1).chain([0]);
            let is_end = |at: usize| {
                let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
                without_prefix(&text[line..at]).is_empty()
            };
            for start in starts {
                let ends = text.match_indices("{%").map(|(end, _)| end);
                for end in ends.filter(|&end| end >= start && is_end(end)) {
                    let expected = nests_somewhere(&text[start..end]);
                    assert_eq!(has_nested_data(&nested, start, end), expected, "{text:?}");
                    found += usize::from(expected);
                }
            }
        }
        assert!(found > 1000, "{found}");
    }
}
