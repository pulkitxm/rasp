use std::fmt::Write as _;
use std::hash::Hash;

use indexmap::IndexMap;

use crate::ast::Node;

#[must_use]
pub fn repeated_groups<'a, K: Hash + Eq>(
    items: impl IntoIterator<Item = Node<'a>>,
    key_of: impl Fn(Node<'a>) -> K,
) -> Vec<Vec<Node<'a>>> {
    let mut groups: IndexMap<K, Vec<Node<'a>>> = IndexMap::new();
    for item in items {
        groups.entry(key_of(item)).or_default().push(item);
    }
    groups
        .into_values()
        .filter(|group| group.len() > 1)
        .collect()
}

#[must_use]
pub fn other_lines(group: &[Node<'_>], item: Node<'_>) -> Vec<usize> {
    group
        .iter()
        .map(|other| other.first_line())
        .filter(|line| *line != item.first_line())
        .collect()
}

#[must_use]
pub fn line_list(lines: &[usize]) -> String {
    let mut list = String::new();
    for (index, line) in lines.iter().enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        _ = write!(list, "{separator}{line}");
    }
    list
}
