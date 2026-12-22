use std::hash::Hash;

use indexmap::IndexMap;

use crate::ast::Node;
use crate::cop::Cx;

#[must_use]
pub fn grouped<'a, K: Hash + Eq>(
    nodes: impl IntoIterator<Item = Node<'a>>,
    key: impl Fn(Node<'a>) -> K,
) -> IndexMap<K, Vec<Node<'a>>> {
    let mut groups: IndexMap<K, Vec<Node<'a>>> = IndexMap::new();
    for node in nodes {
        groups.entry(key(node)).or_default().push(node);
    }
    groups
}

pub fn report_repeated<'a>(
    cx: &Cx<'a>,
    nodes: &[Node<'a>],
    message: impl Fn(Node<'a>, usize) -> String,
) {
    let [first, others @ ..] = nodes else {
        return;
    };
    for node in others {
        let range = node.range();
        let length = range.last_column().saturating_sub(range.column());
        cx.offense(
            cx.range(range.begin_pos(), range.begin_pos() + length),
            message(*node, first.first_line()),
        );
    }
}
