use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;

use super::LeftAlone;
use super::markdown_lines::{FenceTracker, code_spans};
use super::shortcodes;

pub(super) const CODE_TAGS: &[&str] = &["highlight", "codeblock", "code", "mermaid"];

struct Block {
    range: Range<usize>,
    moves: bool,
}

struct Kept<'a> {
    code: &'a str,
    moves_from: Option<&'a str>,
    placeholder: String,
}

static OPEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?:\{%-?\s*|\{\{[<%]\s*)(highlight|codeblock|code|mermaid)\b").ok()
});
static CLOSE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{%-?\s*end(\w+)\s*-?%\}|\{\{[<%]\s*/\s*(\w+)\s*[>%]\}\}").ok());

const BREAKS: &str = "holds Liquid code blocks that formatting would break";

pub(super) fn format_markdown(
    text: &str,
    format: impl Fn(&str) -> Result<String>,
) -> Result<String> {
    let blocks = blocks(text);
    if blocks.is_empty() {
        return format(text);
    }
    let private = '\u{E000}'..='\u{F8FF}';
    let used: HashSet<char> = text.chars().filter(|c| private.contains(c)).collect();
    let Some(mark) = private.into_iter().find(|mark| !used.contains(mark)) else {
        return LeftAlone::because(BREAKS);
    };
    let mut hidden = String::with_capacity(text.len());
    let mut kept = Vec::with_capacity(blocks.len());
    let mut at = 0;
    for Block { range, moves } in blocks {
        let code = text.get(range.clone()).unwrap_or_default();
        let before = text.get(at..range.start).unwrap_or_default();
        let placeholder = placeholder(code, mark);
        hidden.push_str(before);
        hidden.push_str(&placeholder);
        kept.push(Kept {
            code,
            moves_from: moves.then(|| last_line(text.get(..range.start).unwrap_or_default())),
            placeholder,
        });
        at = range.end;
    }
    hidden.push_str(text.get(at..).unwrap_or_default());
    let formatted = format(&hidden)?;
    restore(&formatted, &kept, mark).map_or_else(|| LeftAlone::because(BREAKS), Ok)
}

fn blocks(text: &str) -> Vec<Block> {
    let code = code_blocks(text);
    let shortcodes = shortcodes::blocks(text, &code);
    let mut blocks: Vec<Block> = [(code, false), (shortcodes, true)]
        .into_iter()
        .flat_map(|(ranges, moves)| ranges.into_iter().map(move |range| Block { range, moves }))
        .collect();
    blocks.sort_by_key(|block| (block.range.start, Reverse(block.range.end)));
    let mut end = 0;
    blocks.retain(|block| {
        let apart = block.range.start >= end;
        if apart {
            end = block.range.end;
        }
        apart
    });
    blocks
}

fn code_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    if !["{%", "{{<", "{{%"].iter().any(|tag| text.contains(tag)) {
        return blocks;
    }
    let Some(open) = OPEN.as_ref().filter(|open| open.is_match(text)) else {
        return blocks;
    };
    let ends = ends(text);
    let mut fences = FenceTracker::default();
    let mut start = 0;
    let mut end = 0;
    while start < text.len() {
        if start >= end {
            end = memchr::memchr(b'\n', text.as_bytes().get(start..).unwrap_or_default())
                .map_or(text.len(), |at| start + at + 1);
        }
        let line = text.get(start..end).unwrap_or_default();
        if fences.covers(line) {
            start = end;
            continue;
        }
        let block = open
            .captures(line)
            .and_then(|tag| Some((tag.get(0)?.start(), tag.get(1)?)))
            .filter(|(at, _)| {
                !line.get(..*at).unwrap_or_default().contains('`')
                    || !code_spans(line).iter().any(|span| span.contains(at))
            })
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

fn last_line(text: &str) -> &str {
    text.rsplit(['\n', '\r']).next().unwrap_or_default()
}

fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else if text.contains('\r') && !text.contains('\n') {
        "\r"
    } else {
        "\n"
    }
}

fn restore(formatted: &str, kept: &[Kept<'_>], mark: char) -> Option<String> {
    let mut out = String::with_capacity(formatted.len());
    let mut rest = formatted;
    let ending = line_ending(formatted);
    for block in kept {
        let (before, after) = rest.split_once(block.placeholder.as_str())?;
        out.push_str(before);
        let mut code = block.code.replace("\r\n", "\n");
        if let Some(from) = block.moves_from
            && let Some(moved) = shortcodes::moved(&code, from, last_line(&out))
        {
            code = moved;
        }
        if ending != "\n" {
            code = code.replace('\n', ending);
        }
        out.push_str(&code);
        rest = after;
    }
    out.push_str(rest);
    (!out.contains(mark)).then_some(out)
}

#[cfg(test)]
mod before;
