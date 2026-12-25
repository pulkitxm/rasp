use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::liquid_code::CODE_TAGS;
use super::markdown_lines::{
    FOOTNOTE_INDENT, FenceTracker, after_footnote_label, after_list_marker, code_spans,
    item_column, margin, next_column,
};

static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\{\{<\s*(/?)\s*(\w[\w./-]*)((?:[^{}]|\{[^{]|\}[^}])*?)>\}\}").ok()
});

struct Opened {
    at: usize,
    line: usize,
    item: Option<usize>,
    column: usize,
    quotes: usize,
    alone: bool,
}

#[derive(Default)]
struct Smallest(Vec<(usize, usize)>);

impl Smallest {
    fn push(&mut self, at: usize, value: usize) {
        while self.0.pop_if(|(_, last)| *last >= value).is_some() {}
        self.0.push((at, value));
    }

    fn after(&self, at: usize) -> usize {
        let next = self.0.partition_point(|(start, _)| *start <= at);
        self.0.get(next).map_or(usize::MAX, |(_, value)| *value)
    }
}

pub(super) fn blocks(text: &str, code: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let Some(tag) = TAG.as_ref().filter(|_| text.contains("{{<")) else {
        return blocks;
    };
    let body = oxc_formatter_core::spec::parse_page_front_matter(text)
        .map_or(0, |front_matter| front_matter.raw.len());
    let mut opened: HashMap<&str, Vec<Opened>> = HashMap::new();
    let mut fences = FenceTracker::default();
    let mut tags = tag.captures_iter(text).peekable();
    let in_code = |at: usize| {
        let next = code.partition_point(|block| block.end <= at);
        code.get(next).is_some_and(|block| block.start < at)
    };
    let (mut columns, mut quotes) = (Smallest::default(), Smallest::default());
    let mut below_blank = true;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let Some(tag_at) = tags
            .peek()
            .and_then(|tag| tag.get(0))
            .map(|tag| tag.start())
        else {
            break;
        };
        let shown = start < body || !in_code(start) && fences.covers(line);
        if opened.is_empty() && tag_at >= end {
            start = end;
            continue;
        }
        let mut spans: Option<Vec<Range<usize>>> = None;
        let item = (tag_at < end).then(|| item_column(line)).flatten();
        let edge = margin(line);
        let is_blank = edge.text.trim_start().is_empty();
        if is_blank || below_blank {
            quotes.push(start, edge.quotes);
        }
        if below_blank && !is_blank {
            columns.push(start, edge.column);
        }
        below_blank = is_blank;
        while let Some(tag) = tags.next_if(|tag| tag.get(0).is_some_and(|tag| tag.start() < end)) {
            let (Some(whole), Some(name)) = (tag.get(0), tag.get(2)) else {
                continue;
            };
            let spans = spans.get_or_insert_with(|| code_spans(line));
            let at = whole.start() - start;
            let next = spans.partition_point(|span| span.end <= at);
            if shown
                || in_code(whole.start())
                || spans.get(next).is_some_and(|span| span.start <= at)
            {
                continue;
            }
            if whole.as_str().contains('\n') {
                blocks.push(whole.range());
            }
            if CODE_TAGS.contains(&name.as_str()) {
                continue;
            }
            let closes = tag.get(1).is_some_and(|slash| !slash.is_empty());
            let self_closing = tag
                .get(3)
                .is_some_and(|rest| rest.as_str().trim_end().ends_with('/'));
            if !closes && !self_closing {
                let tags = opened.entry(name.as_str()).or_default();
                tags.push(Opened {
                    at: whole.start(),
                    line: start,
                    item,
                    column: fences.item(),
                    quotes: edge.quotes,
                    alone: stands_alone(text, start, &whole.range()),
                });
            } else if closes
                && let Some(open) = opened.get_mut(name.as_str()).and_then(Vec::pop)
                && (open.line < start && !in_another_item(open.item, item)
                    || whole.as_str().contains('\n'))
            {
                let own_lines = open.alone && stands_alone(text, start, &whole.range());
                let outside = |column: usize, quotes: usize| {
                    quotes < open.quotes || !own_lines && column < open.column
                };
                let ends = || {
                    let below = text.get(end..).and_then(|text| text.split('\n').next());
                    outside(edge.column, edge.quotes)
                        && below.is_some_and(|line| !margin(line).text.trim().is_empty())
                };
                if !outside(columns.after(open.line), quotes.after(open.line)) && !ends() {
                    blocks.push(open.at..whole.end());
                }
            }
        }
        start = end;
    }
    blocks
}

const fn in_another_item(opening: Option<usize>, closing: Option<usize>) -> bool {
    matches!((opening, closing), (Some(opening), Some(closing)) if closing <= opening)
}

fn stands_alone(text: &str, line: usize, tag: &Range<usize>) -> bool {
    let below = text
        .get(tag.end..)
        .map(|rest| rest.trim_start_matches([' ', '\t', '\r']));
    below.is_some_and(|rest| rest.is_empty() || rest.starts_with('\n'))
        && text
            .get(line..tag.end)
            .is_some_and(|line| content(line).len() == tag.len())
}

fn content(line: &str) -> &str {
    let mut text = margin(line).text;
    while let Some(inner) = after_list_marker(text).or_else(|| after_footnote_label(text)) {
        text = margin(inner).text;
    }
    text
}

pub(super) fn moved(code: &str, from: &str, to: &str) -> Option<String> {
    let (old, new) = (indent(from), indent(to));
    if old == new {
        return None;
    }
    let width = columns(&old);
    let quotes = old.matches('>').count();
    let spaced = old.ends_with('>') && new.ends_with(' ');
    let mut lines = code.split('\n');
    let mut out = lines.next()?.to_owned();
    for line in lines {
        out.push('\n');
        if line.trim().is_empty() {
            out.push_str(line);
            continue;
        }
        let (spare, rest) = without_indent(line, width, quotes)?;
        let rest = rest.strip_prefix(' ').filter(|_| spaced).unwrap_or(rest);
        out.push_str(if rest.trim().is_empty() {
            new.trim_end()
        } else {
            &new
        });
        out.extend(std::iter::repeat_n(' ', spare));
        out.push_str(rest);
    }
    Some(out)
}

fn without_indent(line: &str, width: usize, quotes: usize) -> Option<(usize, &str)> {
    let (mut column, mut found) = (0, 0);
    let mut rest = line;
    while column < width
        && let Some(byte) = rest.bytes().next()
    {
        rest = rest.strip_prefix([' ', '\t', '>'])?;
        column = next_column(column, byte);
        found += usize::from(byte == b'>');
    }
    (found == quotes).then_some((column.saturating_sub(width), rest))
}

fn columns(indent: &str) -> usize {
    indent.bytes().fold(0, next_column)
}

fn indent(line: &str) -> String {
    let mut indent = String::new();
    let mut rest = line;
    loop {
        let text = margin(rest).text;
        indent.push_str(rest.strip_suffix(text).unwrap_or_default());
        if let Some(inner) = after_list_marker(text) {
            indent.extend(std::iter::repeat_n(' ', text.len() - inner.len()));
            rest = inner;
        } else if let Some(inner) = after_footnote_label(text) {
            indent.push_str(FOOTNOTE_INDENT);
            rest = inner;
        } else {
            return indent;
        }
    }
}
