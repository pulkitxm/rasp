use crate::lint::checkstyle::javadoc::tree::{Doc, Kind, Node};
use crate::text::span;
use std::borrow::Cow;

pub(super) fn references(doc: &Doc<'_>, use_name: &mut impl FnMut(&str)) {
    for (index, node) in doc.nodes.iter().enumerate() {
        if !matches!(node.kind, Kind::Inline | Kind::Block) {
            continue;
        }
        let tag = doc.tag(node);
        match (node.kind, tag) {
            (Kind::Block, "throws" | "exception") => {
                let argument = doc.children(index).map(|(_, child)| child);
                let argument = argument.take_while(|child| child.kind != Kind::Text);
                let mut argument = argument.filter(|child| child.kind == Kind::Argument);
                if let Some(argument) = argument.next() {
                    use_name(doc.text(argument));
                }
            }
            (Kind::Inline, "value") => value(&content(doc, node, "value"), use_name),
            (Kind::Inline | Kind::Block, _) => {
                let tags: &[&str] = if node.kind == Kind::Block {
                    &["see"]
                } else {
                    &["linkplain", "link", "inheritDoc"]
                };
                if let Some(tag) = tags.iter().find(|known| is_tag(tag, known)) {
                    reference(&content(doc, node, tag), use_name);
                }
            }
            _ => {}
        }
    }
}

fn is_tag(text: &str, tag: &str) -> bool {
    text.strip_prefix(tag)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('#'))
}

fn content<'s>(doc: &Doc<'s>, node: &Node, tag: &str) -> Cow<'s, str> {
    let text = doc.text(node);
    let text = text
        .strip_prefix("{@")
        .map(|text| text.strip_suffix('}').unwrap_or(text))
        .or_else(|| text.strip_prefix('@'))
        .unwrap_or_default();
    let text = text.get(tag.len()..).unwrap_or_default();
    if !text.contains(['\n', '\r']) {
        return Cow::Borrowed(text);
    }
    let mut lines = text.split(['\n', '\r']);
    let mut joined = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        joined.push('\n');
        joined.push_str(line.trim_start_matches(is_blank).trim_start_matches('*'));
    }
    Cow::Owned(joined)
}

const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{c}')
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.') || !c.is_ascii()
}

fn split_word(text: &str, accept: impl Fn(char) -> bool) -> (&str, &str) {
    let end = text.find(|c| !accept(c)).unwrap_or(text.len());
    text.split_at(end)
}

fn first_name(name: &str) -> &str {
    name.split_once('.').map_or(name, |(first, _)| first)
}

fn after_format(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix('"') {
        return rest.split_once('"').map_or("", |(_, rest)| rest);
    }
    let Some(rest) = text.strip_prefix('%') else {
        return text;
    };
    let is_option = |c: char| c.is_ascii_digit() || matches!(c, '-' | '#' | '+' | ' ' | ',' | '.');
    let rest = rest.trim_start_matches(is_option);
    rest.strip_prefix(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(rest)
}

fn value(text: &str, use_name: &mut impl FnMut(&str)) {
    let text = after_format(text.trim_start_matches(is_blank));
    let text = text.trim_start_matches(is_blank);
    let (name, _) = split_word(text, |c| is_word(c) || c == '-');
    use_name(first_name(name));
}

fn reference(text: &str, use_name: &mut impl FnMut(&str)) {
    let text = text.trim_start_matches(is_blank);
    let (name, mut rest) = split_word(text, is_word);
    if name.is_empty() && !rest.starts_with('#') {
        return;
    }
    if let Some(after) = rest.strip_prefix('/') {
        rest = split_word(after, is_word).1;
    }
    if rest.starts_with('<') {
        rest = arguments(rest).map_or("", |(_, rest)| rest);
        rest = split_word(rest, is_word).1;
    }
    if !rest.starts_with('(') {
        use_name(first_name(name));
    }
    if let Some(member) = rest.strip_prefix('#') {
        rest = split_word(member.trim_start_matches(is_blank), is_word).1;
    }
    if let Some(list) = rest.strip_prefix('(') {
        parameters(list.split(')').next().unwrap_or_default(), use_name);
    }
}

fn arguments(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0_u32;
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if depth == 1 => return Some((span(text, 1, at), span(text, at + 1, text.len()))),
            '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn parameters(list: &str, use_name: &mut impl FnMut(&str)) {
    for part in list.split([',', '\n', '\t', '\r', '\u{c}']) {
        for part in part.split("  ") {
            parameter(part.trim_matches(' '), use_name);
        }
    }
}

fn parameter(text: &str, use_name: &mut impl FnMut(&str)) {
    let mut text = text;
    loop {
        let bounded = ["? extends ", "? super "]
            .iter()
            .find_map(|bound| text.strip_prefix(bound));
        let Some(open) = text.find('<') else {
            let name = bounded.unwrap_or_else(|| without_name(text));
            let name = name.trim_end_matches('>');
            use_name(first_name(name.strip_suffix("[]").unwrap_or(name)));
            return;
        };
        let bound = text.len() - bounded.unwrap_or(text).len();
        let inner = arguments(span(text, open, text.len()));
        use_name(first_name(text.get(bound..open).unwrap_or_default()));
        match inner {
            Some((inner, _)) => text = inner,
            None => return,
        }
    }
}

fn without_name(text: &str) -> &str {
    match text.rsplit_once(' ') {
        Some((before, name))
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
        {
            before
        }
        _ => text,
    }
}
