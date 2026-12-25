use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::liquid_code::CODE_TAGS;
use super::markdown_lines::{FenceTracker, after_list_marker, code_spans, item_column, margin};

static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\{\{<\s*(/?)\s*(\w[\w./-]*)((?:[^{}]|\{[^{]|\}[^}])*?)>\}\}").ok()
});

pub(super) fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let Some(tag) = TAG.as_ref().filter(|_| text.contains("{{<")) else {
        return blocks;
    };
    let body = oxc_formatter_core::spec::parse_page_front_matter(text)
        .map_or(0, |front_matter| front_matter.raw.len());
    let mut opened: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    let mut fences = FenceTracker::default();
    let mut tags = tag.captures_iter(text).peekable();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let shown = start < body || fences.covers(line);
        let mut code: Option<Vec<Range<usize>>> = None;
        while let Some(tag) = tags.next_if(|tag| tag.get(0).is_some_and(|tag| tag.start() < end)) {
            let (Some(whole), Some(name)) = (tag.get(0), tag.get(2)) else {
                continue;
            };
            let spans = code.get_or_insert_with(|| code_spans(line));
            let at = whole.start() - start;
            let next = spans.partition_point(|span| span.end <= at);
            if shown || spans.get(next).is_some_and(|span| span.start <= at) {
                continue;
            }
            if whole.as_str().contains('\n') {
                blocks.push(whole.range());
            }
            if CODE_TAGS.contains(&name.as_str()) {
                continue;
            }
            let closes = tag.get(1).is_some_and(|slash| !slash.is_empty());
            let alone = tag
                .get(3)
                .is_some_and(|rest| rest.as_str().trim_end().ends_with('/'));
            if !closes && !alone {
                let tags = opened.entry(name.as_str()).or_default();
                tags.push((whole.start(), start));
            } else if closes
                && let Some((from, first)) = opened.get_mut(name.as_str()).and_then(Vec::pop)
                && (first < start && !in_another_item(text.get(first..), line)
                    || whole.as_str().contains('\n'))
            {
                blocks.push(from..whole.end());
            }
        }
        start = end;
    }
    blocks
}

fn in_another_item(opening: Option<&str>, closing: &str) -> bool {
    let opening = opening.and_then(|text| text.split('\n').next());
    let columns = (opening.and_then(item_column), item_column(closing));
    matches!(columns, (Some(opening), Some(closing)) if closing <= opening)
}

pub(super) fn moved(code: &str, from: &str, to: &str) -> Option<String> {
    let (old, new) = (indent(from)?, indent(to)?);
    if old == new {
        return None;
    }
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
        let edge = line.trim_end();
        let (indent, rest) = edge.split_at_checked(old.len()).unwrap_or((edge, ""));
        let rest = rest.strip_prefix(' ').filter(|_| spaced).unwrap_or(rest);
        let end = line.get(edge.len()..).unwrap_or_default();
        let blank = indent.bytes().all(|byte| matches!(byte, b' ' | b'>'));
        if !blank || indent.matches('>').count() != quotes {
            return None;
        }
        out.push_str(if rest.is_empty() {
            new.trim_end()
        } else {
            &new
        });
        out.push_str(rest);
        out.push_str(end);
    }
    Some(out)
}

fn indent(line: &str) -> Option<String> {
    let mut text = margin(line).text;
    while let Some(rest) = after_list_marker(text) {
        text = margin(rest).text;
    }
    let prefix = line.strip_suffix(text)?;
    (!prefix.contains('\t')).then(|| prefix.replace(|c| c != '>', " "))
}
