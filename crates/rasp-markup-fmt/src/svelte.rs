use crate::ast::{Attribute, Node, NodeKind, Root, TextNode};

enum Part {
    Options,
    Module,
    Instance,
    Style,
}

fn part(node: &Node) -> Option<Part> {
    let NodeKind::Element(element) = &node.kind else {
        return None;
    };
    if element.tag_name == "svelte:options" {
        return Some(Part::Options);
    }
    if element.tag_name == "style" {
        return Some(Part::Style);
    }
    if element.tag_name != "script" {
        return None;
    }
    let module = element.attrs.iter().any(|attr| match attr {
        Attribute::Native(native) => {
            native.name == "module"
                || native.name == "context"
                    && native.value.is_some_and(|(value, _)| value == "module")
        }
        _ => false,
    });
    Some(if module { Part::Module } else { Part::Instance })
}

fn is_blank(node: &Node) -> bool {
    matches!(&node.kind, NodeKind::Text(text) if text.raw.trim().is_empty())
}

fn is_ignore_range_end(node: &Node) -> bool {
    matches!(&node.kind, NodeKind::Comment(comment)
        if matches!(comment.raw.trim(), "prettier-ignore-start" | "prettier-ignore-end"))
}

fn on_own_lines(comments: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let mut nodes = Vec::new();
    let mut comments = comments.into_iter().peekable();
    while let Some(comment) = comments.next() {
        nodes.push(comment);
        let mut line_breaks = 0;
        while let Some(blank) = comments.next_if(is_blank) {
            line_breaks += blank.raw.matches('\n').count();
        }
        let raw = if line_breaks > 1 { "\n\n" } else { "\n" };
        nodes.push(Node {
            kind: NodeKind::Text(TextNode {
                raw,
                line_breaks: raw.len(),
                start: 0,
            }),
            raw,
        });
    }
    nodes
}

pub(crate) fn top_level_parts(root: Root<'_>) -> Vec<Root<'_>> {
    let mut options = Vec::new();
    let mut module = Vec::new();
    let mut instance = Vec::new();
    let mut markup = Vec::new();
    let mut styles = Vec::new();
    let mut pending = Vec::new();
    let mut after_part = false;
    for node in root.children {
        if let Some(found) = part(&node) {
            let bucket = match found {
                Part::Options => &mut options,
                Part::Module => &mut module,
                Part::Instance => &mut instance,
                Part::Style => &mut styles,
            };
            bucket.extend(on_own_lines(std::mem::take(&mut pending)));
            bucket.push(node);
            after_part = true;
        } else if is_blank(&node) {
            if after_part {
                after_part = false;
            } else if pending.is_empty() {
                markup.push(node);
            } else {
                pending.push(node);
            }
        } else {
            after_part = false;
            if matches!(node.kind, NodeKind::Comment(..)) && !is_ignore_range_end(&node) {
                pending.push(node);
            } else {
                markup.append(&mut pending);
                markup.push(node);
            }
        }
    }
    markup.append(&mut pending);
    [options, module, instance, markup, styles]
        .into_iter()
        .filter(|children| children.iter().any(|node| !is_blank(node)))
        .map(|children| Root { children })
        .collect()
}

pub(crate) fn has_adjacent_text(part: &Root<'_>) -> bool {
    part.children.windows(2).any(|pair| {
        matches!(
            pair,
            [
                Node {
                    kind: NodeKind::Text(..),
                    ..
                },
                Node {
                    kind: NodeKind::Text(..),
                    ..
                }
            ]
        )
    })
}
