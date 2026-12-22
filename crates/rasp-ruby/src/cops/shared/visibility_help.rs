use crate::ast::{Child, Node};
use crate::kind::Kind;

pub const VISIBILITIES: [&str; 3] = ["private", "protected", "public"];

#[must_use]
pub fn has_symbol_argument(node: Node<'_>, name: &str) -> bool {
    node.arguments()
        .iter()
        .any(|arg| arg.is(Kind::Sym) && arg.sym(0) == Some(name))
}

#[must_use]
pub fn naming_sibling<'a>(node: Node<'a>, methods: &[&str]) -> Option<&'a str> {
    let siblings = node.right_siblings();
    let mut calls = siblings.into_iter().rev().filter_map(Child::node);
    calls
        .find(|call| {
            call.is(Kind::Send)
                && call.receiver().is_none()
                && call.is_method_in(methods)
                && has_symbol_argument(*call, node.method_name())
        })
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
        let siblings = node.left_siblings();
        let mut calls = siblings.into_iter().rev().filter_map(Child::node);
        calls
            .find(|&call| is_visibility_block(call))
            .map(Node::method_name)
    };
    inline.flatten().or_else(block).unwrap_or("public")
}
