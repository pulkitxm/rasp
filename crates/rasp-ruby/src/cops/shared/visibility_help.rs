use std::collections::HashMap;

use crate::ast::Node;
use crate::kind::Kind;
use crate::source::to_u32;

pub const VISIBILITIES: [&str; 3] = ["private", "protected", "public"];

#[derive(Debug, Default)]
pub(crate) struct Visibility {
    naming: HashMap<(u32, Box<str>), Vec<u32>>,
    blocks: HashMap<u32, Vec<u32>>,
}

impl Visibility {
    pub(crate) fn new(root: Option<Node<'_>>) -> Self {
        let mut found = Self::default();
        let nodes = root.into_iter().flat_map(Node::each_node);
        for call in nodes.filter(|node| node.is(Kind::Send)) {
            let Some((parent, index)) = call.parent().zip(call.sibling_index()) else {
                continue;
            };
            let index = to_u32(index);
            if is_visibility_block(call) {
                found.blocks.entry(parent.id()).or_default().push(index);
            }
            let names = call.arguments().into_iter().filter(|arg| arg.is(Kind::Sym));
            for name in names.filter_map(|name| name.sym(0)) {
                let key = (parent.id(), name.into());
                found.naming.entry(key).or_default().push(index);
            }
        }
        found
    }
}

fn naming_calls<'a>(parent: Node<'a>, name: &str) -> impl DoubleEndedIterator<Item = Node<'a>> {
    let calls = parent.visibility().naming.get(&(parent.id(), name.into()));
    calls
        .into_iter()
        .flatten()
        .filter_map(move |&index| parent.node(index as usize))
}

#[must_use]
pub fn is_named_by_sibling(node: Node<'_>, name: &str, method: &str) -> bool {
    node.parent()
        .is_some_and(|parent| naming_calls(parent, name).any(|call| call.is_method(method)))
}

#[must_use]
pub fn naming_sibling<'a>(node: Node<'a>, methods: &[&str]) -> Option<&'a str> {
    naming_calls(node.parent()?, node.method_name())
        .rev()
        .take_while(|call| call.sibling_index() > node.sibling_index())
        .find(|call| call.receiver().is_none() && call.is_method_in(methods))
        .map(Node::method_name)
}

#[must_use]
pub fn is_visibility_block(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.receiver().is_none()
        && node.is_method_in(&VISIBILITIES)
}

#[must_use]
pub fn node_visibility(node: Node<'_>) -> &str {
    let inline = node.is(Kind::Def).then(|| {
        node.parent()
            .filter(|parent| {
                parent.is_adjacent_def_modifier() && parent.is_method_in(&VISIBILITIES)
            })
            .map(Node::method_name)
            .or_else(|| naming_sibling(node, &VISIBILITIES))
    });
    let block = || {
        let (parent, own) = node.parent().zip(node.sibling_index())?;
        let blocks = node.visibility().blocks.get(&parent.id())?;
        let before = blocks.partition_point(|&index| (index as usize) < own);
        let nearest = blocks.get(before.checked_sub(1)?)?;
        parent.node(*nearest as usize).map(Node::method_name)
    };
    inline.flatten().or_else(block).unwrap_or("public")
}

#[must_use]
pub fn is_non_public(node: Node<'_>) -> bool {
    let has_modifier = node.is_any_def()
        && node.parent().is_some_and(|parent| {
            parent.is_adjacent_def_modifier()
                && parent.is_method_in(&["private", "protected", "private_class_method"])
        });
    has_modifier || node_visibility(node) != "public"
}
