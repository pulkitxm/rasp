use oxc_markdown_parser::unicode::is_whitespace;

use super::{
    ast::{Kind, NO_OFFSET, Node, Position},
    html::is_html_comment,
    words,
};

type Prepared<T> = Result<T, &'static str>;

pub fn slice(source: &str, position: Position) -> Prepared<&str> {
    let (start, end) = (position.start.offset, position.end.offset);
    if start == NO_OFFSET || end == NO_OFFSET {
        return Err("a construct has no source position");
    }
    source.get(start..end).ok_or("a construct has no source position")
}

pub fn prepare(root: &mut Node, source: &str, tab_width: usize) -> Prepared<()> {
    prepare_node(root, source)?;
    align_lists(root, source, tab_width, true)
}

const fn holds_inline(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Emphasis
            | Kind::Strong
            | Kind::Delete
            | Kind::Link { .. }
            | Kind::LinkReference { .. }
            | Kind::TableCell
            | Kind::Paragraph
            | Kind::Heading(_)
    )
}

fn is_single_character(value: &str) -> bool {
    let rest = value.strip_prefix('\\').filter(|rest| !rest.is_empty()).unwrap_or(value);
    rest.chars().count() == 1
}

fn is_quoted_break(slice: &str) -> bool {
    slice
        .strip_prefix('\n')
        .and_then(|rest| rest.trim_start_matches(' ').strip_prefix('>'))
        .is_some_and(|rest| rest.bytes().all(|b| matches!(b, b' ' | b'>')))
}

fn prepare_node(node: &mut Node, source: &str) -> Prepared<()> {
    let inline = holds_inline(&node.kind);
    let paragraph = node.kind == Kind::Paragraph;
    let children = std::mem::take(&mut node.children);
    let mut merged: Vec<Node> = Vec::with_capacity(children.len());
    for mut child in children {
        match &mut child.kind {
            Kind::Html(value) if !inline && !is_html_comment(value) => {
                child.kind = Kind::Jsx(std::mem::take(value));
            }
            Kind::Text { value, .. } => {
                if !matches!(value.as_str(), "*" | "_") && is_single_character(value) {
                    let raw = slice(source, child.position)?;
                    if raw.len() != value.len() && !is_quoted_break(raw) {
                        *value = raw.to_string();
                    }
                }
                if let Some(Node { kind: Kind::Text { value: previous, .. }, position, .. }) =
                    merged.last_mut()
                {
                    previous.push_str(value);
                    position.end = child.position.end;
                    continue;
                }
            }
            Kind::Code { indented, .. } => {
                let raw = slice(source, child.position)?;
                let raw = raw.strip_prefix('\n').unwrap_or(raw);
                *indented = raw.starts_with("    ") || raw.starts_with('\t');
            }
            _ => {}
        }
        prepare_node(&mut child, source)?;
        merged.push(child);
    }
    let last = merged.len().saturating_sub(1);
    let is_space = |c: char| matches!(c, '\t' | '\n' | '\u{c}' | '\r' | ' ');
    for (index, child) in merged.iter_mut().enumerate() {
        let Kind::Text { value, .. } = &child.kind else { continue };
        let mut value = value.as_str();
        if paragraph && index == 0 {
            value = value.trim_start_matches(is_space);
        }
        if paragraph && index == last {
            value = value.trim_end_matches(is_space);
        }
        let words = words::split(value);
        child.kind = Kind::Sentence { spaced_cjk: words::spaces_cjk(&words) };
        child.children = words;
    }
    if let Kind::List { indented_code, .. } = &mut node.kind {
        *indented_code = merged.iter().any(holds_indented_code);
    }
    node.children = merged;
    Ok(())
}

fn holds_indented_code(node: &Node) -> bool {
    match node.kind {
        Kind::List { indented_code, .. } => indented_code,
        Kind::Code { indented, .. } => indented,
        _ => node.children.iter().any(holds_indented_code),
    }
}

pub struct ItemMarker {
    pub number: u64,
    pub spaces: usize,
}

pub fn item_marker(item: &Node, source: &str) -> Prepared<ItemMarker> {
    let raw = slice(source, item.position)?.trim_start_matches(is_whitespace);
    let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
    let number = raw[..digits].parse().map_err(|_| "a list marker could not be read")?;
    let spaces = raw[digits..].chars().skip(1).take_while(|c| is_whitespace(*c)).count();
    Ok(ItemMarker { number, spaces })
}

fn align_lists(node: &mut Node, source: &str, tab_width: usize, aligned: bool) -> Prepared<()> {
    let mut inherited = aligned;
    if node.is_list() && !node.children.is_empty() {
        let own = aligned && is_aligned(node, source, tab_width)?;
        if let Kind::List { aligned, .. } = &mut node.kind {
            *aligned = own;
        }
        inherited = own;
    }
    for child in &mut node.children {
        align_lists(child, source, tab_width, inherited)?;
    }
    Ok(())
}

fn is_aligned(list: &Node, source: &str, tab_width: usize) -> Prepared<bool> {
    if !matches!(list.kind, Kind::List { ordered: true, .. }) {
        return Ok(true);
    }
    let first = &list.children[0];
    if item_marker(first, source)?.spaces > 1 {
        return Ok(true);
    }
    let start = |item: &Node| item.children.first().map(|child| child.position.start.column - 1);
    let Some(first_start) = start(first) else { return Ok(false) };
    let at_stop = tab_width != 0 && first_start.is_multiple_of(tab_width);
    let Some(second) = list.children.get(1) else { return Ok(at_stop) };
    if start(second) != Some(first_start) {
        return Ok(false);
    }
    Ok(at_stop || item_marker(second, source)?.spaces > 1)
}
