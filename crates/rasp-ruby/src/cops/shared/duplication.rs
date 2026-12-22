use indexmap::IndexMap;

use crate::ast::Node;

#[must_use]
pub fn consecutive_duplicates<'a>(nodes: impl IntoIterator<Item = Node<'a>>) -> Vec<Node<'a>> {
    let mut groups: IndexMap<Node<'a>, Vec<Node<'a>>> = IndexMap::new();
    for node in nodes {
        groups.entry(node).or_default().push(node);
    }
    groups
        .into_values()
        .flat_map(|group| group.into_iter().skip(1))
        .collect()
}
