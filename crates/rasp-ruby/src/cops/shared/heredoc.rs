use crate::ast::{LocKey, Node};
use crate::kind::Kind;
use crate::source::{RubyStr, is_space};
use crate::strings::width_after;
use crate::util::spaces;

#[must_use]
pub fn indent_level(text: &str) -> usize {
    text.split_inclusive('\n')
        .filter(|line| !(line.is_blank() && line.ends_with('\n')))
        .map(RubyStr::indentation)
        .min()
        .unwrap_or(0)
}

#[must_use]
pub fn reindent(text: &str, from: usize, to: usize) -> String {
    let indentation = spaces(to);
    text.split_inclusive('\n')
        .map(|line| {
            let is_indented = line.bytes().take(from).len() == from
                && line
                    .chars()
                    .take(from)
                    .all(|c| is_space(c) && !matches!(c, '\r' | '\n'));
            if is_indented {
                format!("{indentation}{}", &line[from..])
            } else {
                line.to_owned()
            }
        })
        .collect()
}

fn text_lines(node: Node<'_>) -> Vec<&str> {
    let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd))
    else {
        return Vec::new();
    };
    let mut others = Vec::new();
    for inner in node.each_node().skip(1) {
        if inner.is(Kind::Begin) {
            others.push((inner.first_line() + 1, inner.range().last_line()));
        }
        if let (Some(body), Some(end)) = (
            inner.loc(LocKey::HeredocBody),
            inner.loc(LocKey::HeredocEnd),
        ) {
            others.push((body.first_line(), end.first_line()));
        }
    }
    others.sort_unstable();
    let mut others = others.into_iter().peekable();
    let mut covered = 0;
    (body.first_line()..end.first_line())
        .zip(body.source().split_inclusive('\n'))
        .filter(|(number, _)| {
            while let Some((_, last)) = others.next_if(|(first, _)| first <= number) {
                covered = covered.max(last);
            }
            covered < *number
        })
        .map(|(_, line)| line.trim_end_matches('\n'))
        .collect()
}

fn blanks(line: &str) -> &str {
    line.split(|c| c != ' ' && c != '\t').next().unwrap_or("")
}

fn least_widths<'t>(lines: impl Iterator<Item = &'t str>) -> Option<(usize, usize)> {
    let mut carried = 0;
    let mut least: Option<(usize, usize)> = None;
    for line in lines {
        let indent = blanks(line);
        let whole = width_after(carried, indent.as_bytes());
        if indent.len() == line.len() {
            carried = whole;
            continue;
        }
        carried = 0;
        let own = width_after(0, indent.as_bytes());
        least = Some(least.map_or((whole, own), |(old, new)| (old.min(whole), new.min(own))));
    }
    least
}

fn is_continued(line: &&str) -> bool {
    line.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

fn left_by_ruby(line: &str, level: usize) -> (&str, usize) {
    let indent = blanks(line);
    let mut width = 0;
    let removed = indent
        .bytes()
        .take_while(|byte| {
            width = width_after(width, &[*byte]);
            width <= level
        })
        .count();
    let is_escaped = line[indent.len()..].starts_with('\\');
    let missing = level.saturating_sub(width_after(0, indent.as_bytes()));
    (&line[removed..], if is_escaped { missing } else { 0 })
}

#[must_use]
pub fn other_readings(node: Node<'_>) -> Vec<Vec<(&str, usize)>> {
    if node.source().starts_with("<<~'") {
        return Vec::new();
    }
    let lines = text_lines(node);
    let read = |level: usize| {
        let lines = lines.iter();
        lines.map(|line| left_by_ruby(line, level)).collect()
    };
    if lines.iter().any(is_continued) {
        return vec![read(0)];
    }
    match least_widths(lines.iter().copied()) {
        Some((carried, own)) if carried != own => vec![read(carried), read(own)],
        _ => Vec::new(),
    }
}

#[must_use]
pub fn counts_blank_lines(node: Node<'_>) -> bool {
    let lines = text_lines(node);
    let is_blank = |line: &&str| blanks(line).len() == line.len();
    let without = lines
        .iter()
        .map(|line| if is_blank(line) { "" } else { line });
    lines.iter().all(is_blank)
        || lines.iter().any(is_continued)
        || least_widths(lines.iter().copied()) != least_widths(without)
}
