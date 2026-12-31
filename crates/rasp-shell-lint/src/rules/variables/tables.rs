use std::collections::BTreeSet;

use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn names<'s>(script: &'s Script<'_>) -> BTreeSet<&'s str> {
    script
        .events()
        .all
        .iter()
        .filter(|event| event.attributes.table)
        .map(|event| event.name.as_ref())
        .collect()
}

pub(super) fn is_key(script: &Script<'_>, tables: &BTreeSet<&str>, id: Id) -> bool {
    if !matches!(script.tree.node(id), Some(Node::Arithm(_))) {
        return false;
    }
    script
        .tree
        .with_ancestors(id)
        .take_while(|id| !matches!(script.tree.node(*id), Some(Node::Stmt(_))))
        .filter(|id| script.tree.role(*id) == Role::Index)
        .any(|index| {
            script.tree.ancestors(index).any(|id| {
                matches!(script.tree.node(id), Some(Node::Assign(assign))
                    if words::assign_name(assign).is_some_and(|name| tables.contains(name)))
            })
        })
}
