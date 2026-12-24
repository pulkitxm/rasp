use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static OPEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?:\{%-?\s*|\{\{[<%]\s*)(highlight|codeblock|code|mermaid)\b").ok()
});
static CLOSE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{%-?\s*end(\w+)\s*-?%\}|\{\{[<%]\s*/\s*(\w+)\s*[>%]\}\}").ok());

pub(super) fn format_markdown<E>(
    text: &str,
    format: impl Fn(&str) -> Result<String, E>,
) -> Result<String, E> {
    let blocks = blocks(text);
    if blocks.is_empty() {
        return format(text);
    }
    let private = '\u{E000}'..='\u{F8FF}';
    let used: HashSet<char> = text.chars().filter(|c| private.contains(c)).collect();
    let Some(mark) = private.into_iter().find(|mark| !used.contains(mark)) else {
        return Ok(text.to_owned());
    };
    let mut hidden = String::with_capacity(text.len());
    let mut kept = Vec::with_capacity(blocks.len());
    let mut at = 0;
    for block in blocks {
        let code = text.get(block.clone()).unwrap_or_default();
        let placeholder = placeholder(code, mark);
        hidden.push_str(text.get(at..block.start).unwrap_or_default());
        hidden.push_str(&placeholder);
        kept.push((code, placeholder));
        at = block.end;
    }
    hidden.push_str(text.get(at..).unwrap_or_default());
    let formatted = format(&hidden)?;
    Ok(restore(&formatted, &kept, mark).unwrap_or_else(|| text.to_owned()))
}

fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    if !["{%", "{{<", "{{%"].iter().any(|tag| text.contains(tag)) {
        return blocks;
    }
    let Some(open) = OPEN.as_ref().filter(|open| open.is_match(text)) else {
        return blocks;
    };
    let ends = ends(text);
    let mut fence: Option<&str> = None;
    let mut start = 0;
    let mut end = 0;
    while start < text.len() {
        if start >= end {
            end = memchr::memchr(b'\n', text.as_bytes().get(start..).unwrap_or_default())
                .map_or(text.len(), |at| start + at + 1);
        }
        let line = text.get(start..end).unwrap_or_default();
        let code = line.trim_start_matches([' ', '\t', '>']).trim_end();
        if let Some(marker) = fence {
            if code.starts_with(marker) && code.trim_matches(|c| marker.starts_with(c)).is_empty() {
                fence = None;
            }
            start = end;
            continue;
        }
        fence = fence_marker(code);
        let block = open
            .captures(line)
            .filter(|_| fence.is_none())
            .and_then(|tag| Some((tag.get(0)?.start(), tag.get(1)?)))
            .filter(|(at, _)| line.get(..*at).unwrap_or_default().matches('`').count() % 2 == 0)
            .and_then(|(at, name)| {
                let after = start + name.end();
                let ends = ends.get(name.as_str())?;
                let next = ends.partition_point(|end| end.start < after);
                ends.get(next).map(|closed| start + at..closed.end)
            });
        start = block.map_or(end, |block| {
            let next = block.end;
            blocks.push(block);
            next
        });
    }
    blocks
}

fn ends(text: &str) -> HashMap<&str, Vec<Range<usize>>> {
    let mut ends: HashMap<&str, Vec<Range<usize>>> = HashMap::new();
    for tag in CLOSE.iter().flat_map(|close| close.captures_iter(text)) {
        if let (Some(whole), Some(name)) = (tag.get(0), tag.get(1).or_else(|| tag.get(2))) {
            ends.entry(name.as_str()).or_default().push(whole.range());
        }
    }
    ends
}

fn fence_marker(line: &str) -> Option<&str> {
    let first = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = line.len() - line.trim_start_matches(first).len();
    let info = line.get(length..)?;
    (length > 2 && !(first == '`' && info.contains('`')))
        .then(|| line.get(..length))
        .flatten()
}

fn placeholder(code: &str, mark: char) -> String {
    let (open, close) = if code.starts_with("{%") {
        ("{% ", " %}")
    } else {
        ("{{< ", " >}}")
    };
    let edges = open.len() + close.len();
    let width = if code.contains('\n') {
        1
    } else {
        code.chars().count().saturating_sub(edges).max(1)
    };
    [open, &String::from(mark).repeat(width), close].concat()
}

fn restore(formatted: &str, kept: &[(&str, String)], mark: char) -> Option<String> {
    let mut out = String::with_capacity(formatted.len());
    let mut rest = formatted;
    for (code, placeholder) in kept {
        let (before, after) = rest.split_once(placeholder.as_str())?;
        out.push_str(before);
        out.push_str(code);
        rest = after;
    }
    out.push_str(rest);
    (!out.contains(mark)).then_some(out)
}

#[cfg(test)]
mod before;
