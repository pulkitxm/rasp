use super::scan::Shape;
use super::tree::{Doc, Kind, Node, is_blank, is_space};
use crate::lint::{File, Finding};
use std::collections::HashSet;

const RULE: &str = "SummaryJavadoc";

pub(super) fn check(file: &File<'_>, doc: &Doc<'_>, found: &mut Vec<Finding>) {
    let mut report = |at: u32, message: &str| {
        found.push(file.finding(RULE, at, message.to_owned()));
    };
    let start = doc.nodes.get(1).map_or(doc.start, |first| first.start);
    if let Some(index) = leading_summary(doc).or_else(|| nested_summary(doc)) {
        if !is_good_summary(doc, index) {
            let message = "Write a full sentence that ends with a period in `{@summary}`";
            report(doc.nodes[index].start, message);
        }
        return;
    }
    if is_inherited(doc) {
        return;
    }
    let returns = returns(doc);
    if !returns.is_empty() {
        for (at, _) in returns.iter().filter(|(_, filled)| !filled) {
            report(*at, "Say what is returned in `{@return}`");
        }
        return;
    }
    if !has_sentence(doc) {
        let message = "Start the comment with a summary sentence that ends with a period";
        report(start, message);
    } else if is_forbidden(&plain(doc, 1, doc.description())) {
        report(
            start,
            "Start the summary with a capitalized fragment, not with a filler phrase",
        );
    }
}

fn is_layout(doc: &Doc<'_>, node: &Node) -> bool {
    match node.kind {
        Kind::Text => is_blank(doc.text(node)),
        Kind::Inline | Kind::Comment | Kind::Block | Kind::Argument => false,
        _ => true,
    }
}

fn leading_summary(doc: &Doc<'_>) -> Option<usize> {
    for (index, node) in doc.nodes.iter().enumerate().take(doc.description()) {
        if node.kind == Kind::Inline {
            match doc.tag(node) {
                "summary" => return Some(index),
                "code" | "literal" | "link" | "linkplain" | "inheritDoc" | "docRoot" | "value"
                | "index" | "systemProperty" | "snippet" => return None,
                _ => {}
            }
        } else if !is_layout(doc, node) {
            return None;
        }
    }
    None
}

fn nested_summary(doc: &Doc<'_>) -> Option<usize> {
    let mut filled = HashSet::new();
    for (index, node) in doc.nodes.iter().enumerate().take(doc.description()) {
        let is_nested = node.parent != 0 && !filled.contains(&node.parent);
        if node.kind == Kind::Inline && is_nested && doc.tag(node) == "summary" {
            return Some(index);
        }
        if !is_layout(doc, node) {
            filled.insert(node.parent);
        }
    }
    None
}

fn is_good_summary(doc: &Doc<'_>, summary: usize) -> bool {
    let end = doc.nodes[summary].last;
    let mut index = summary + 1;
    let mut good = false;
    while index < end {
        let node = &doc.nodes[index];
        if node.kind == Kind::Inline {
            good = false;
            index = node.last;
            continue;
        }
        if !is_layout(doc, node) {
            good = doc.text(node).trim_end().ends_with('.');
        }
        index += 1;
    }
    good && !is_forbidden(&plain(doc, summary + 1, end))
}

fn is_inherited(doc: &Doc<'_>) -> bool {
    for (_, node) in doc.children(0) {
        match node.kind {
            Kind::Inline if doc.tag(node) == "inheritDoc" => return true,
            Kind::Element(_) | Kind::Block => return false,
            Kind::Text if !is_blank(doc.text(node)) => return false,
            _ => {}
        }
    }
    false
}

fn returns(doc: &Doc<'_>) -> Vec<(u32, bool)> {
    let is_return = |node: &Node| node.kind == Kind::Inline && doc.tag(node) == "return";
    if !doc.nodes.iter().any(is_return) {
        return Vec::new();
    }
    let mut filled = 0_usize;
    let before: Vec<usize> = doc
        .nodes
        .iter()
        .map(|node| {
            let count = filled;
            filled += usize::from(!is_layout(doc, node));
            count
        })
        .collect();
    doc.nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| is_return(node))
        .map(|(index, node)| {
            let end = before.get(node.last).copied().unwrap_or(filled);
            (node.start, end > before[index] + 1)
        })
        .collect()
}

fn ends_sentence(text: &str) -> bool {
    text.match_indices('.').any(|(at, _)| {
        text[at + 1..]
            .chars()
            .next()
            .is_none_or(is_space)
    })
}

fn has_sentence(doc: &Doc<'_>) -> bool {
    let mut started = false;
    for (index, node) in doc.children(0) {
        let visible = match node.kind {
            Kind::Block => return false,
            Kind::Text => index..index + 1,
            Kind::Element(Shape::Closed | Shape::Unclosed) if !started => index..node.last,
            _ => continue,
        };
        for index in visible {
            let inner = &doc.nodes[index];
            if inner.kind == Kind::Text && !inner.in_inline {
                let text = doc.text(inner);
                if ends_sentence(text) {
                    return true;
                }
                if text.contains('.') {
                    return has_any_sentence(doc);
                }
                started |= !is_blank(text);
            }
        }
    }
    false
}

fn has_any_sentence(doc: &Doc<'_>) -> bool {
    let mut at = doc.start;
    for node in &doc.nodes {
        if node.kind == Kind::Text {
            if ends_token(doc.between(at, node.start)) || ends_sentence(doc.text(node)) {
                return true;
            }
            at = node.end;
        }
    }
    ends_token(doc.between(at, doc.end))
}

fn ends_token(text: &str) -> bool {
    text.match_indices('.').any(|(at, _)| {
        text[at + 1..]
            .chars()
            .next()
            .is_none_or(|c| is_space(c) || c == '}')
    })
}

fn plain(doc: &Doc<'_>, first: usize, last: usize) -> String {
    let mut text = String::new();
    let mut index = first;
    while let Some(node) = doc.nodes.get(index).filter(|_| index < last) {
        let is_break = matches!(
            node.kind,
            Kind::Newline | Kind::NameNewline | Kind::Asterisk
        );
        let part = if is_break { " " } else { doc.text(node) };
        for c in part.chars() {
            if !is_space(c) {
                text.push(c);
            } else if !text.is_empty() && !text.ends_with(' ') {
                text.push(' ');
            }
        }
        index = node.last;
    }
    text.truncate(text.trim_end().len());
    text
}

fn is_forbidden(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        || text.starts_with("@return the")
        || text.starts_with("This method returns ")
        || text
            .strip_prefix("A {@code ")
            .and_then(|rest| rest.split_once('}'))
            .is_some_and(|(name, rest)| {
                !name.is_empty()
                    && name.chars().all(|c| c.is_ascii_alphanumeric())
                    && rest.starts_with(" is a ")
            })
}
