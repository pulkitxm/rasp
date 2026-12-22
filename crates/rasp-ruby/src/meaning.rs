use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::ast::{Child, Node};
use crate::kind::Kind;

#[must_use]
pub fn fingerprint(root: Option<Node<'_>>) -> u64 {
    let mut hasher = DefaultHasher::new();
    root.map(|node| hash_node(node, &mut hasher))
        .hash(&mut hasher);
    hasher.finish()
}

fn text_parts<'a>(node: Node<'a>, out: &mut Vec<Child<'a>>) {
    for child in node.children() {
        let Child::Node(part) = child else {
            out.push(child);
            continue;
        };
        let only = part.child(0).node();
        if part.is(Kind::Dstr) {
            text_parts(part, out);
        } else if part.is(Kind::Begin)
            && part.child_count() == 1
            && only.is_some_and(|n| n.is_any(&[Kind::Str, Kind::Dstr]))
        {
            text_parts(part, out);
        } else {
            out.push(child);
        }
    }
}

fn hash_text(node: Node<'_>, hasher: &mut DefaultHasher) {
    let mut parts = Vec::new();
    text_parts(node, &mut parts);
    let mut text = Vec::new();
    for part in parts {
        match part {
            Child::Node(inner) if inner.is(Kind::Str) => {
                text.extend_from_slice(inner.child(0).bytes().unwrap_or_default());
            }
            Child::Str(bytes) => text.extend_from_slice(bytes),
            Child::Node(inner) => {
                std::mem::take(&mut text).hash(hasher);
                hash_node(inner, hasher);
            }
            _ => {}
        }
    }
    text.hash(hasher);
}

fn hash_node(node: Node<'_>, hasher: &mut DefaultHasher) {
    if node.is_any(&[Kind::Str, Kind::Dstr]) {
        Kind::Str.hash(hasher);
        hash_text(node, hasher);
        return;
    }
    node.kind().hash(hasher);
    node.child_count().hash(hasher);
    for child in node.children() {
        match child {
            Child::Node(inner) => hash_node(inner, hasher),
            Child::None => 0u8.hash(hasher),
            Child::Sym(name) => name.hash(hasher),
            Child::Str(bytes) => bytes.hash(hasher),
            Child::Int(value) => value.hash(hasher),
            Child::Float(value) => value.hash(hasher),
        }
    }
}
