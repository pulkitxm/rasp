use std::collections::HashMap;

use super::task_name;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["task"],
    make: |_| Box::new(Desc::default()),
    ..CopDef::new("Rake/Desc")
};

crate::patterns! {
    PREREQUISITES = r"(send nil? :task (hash (pair _ array)))";
}

#[derive(Default)]
struct Desc<'a> {
    first_equal: HashMap<(u32, Node<'a>), Node<'a>>,
}

impl<'a> Desc<'a> {
    fn has_description(&mut self, node: Node<'a>) -> bool {
        let block = node
            .parent()
            .filter(|parent| parent.is(Kind::Block) && parent.node(0) == Some(node));
        let task = block.unwrap_or(node);
        let Some(parent) = task.parent() else {
            return false;
        };
        if !parent.is_any(&[Kind::Begin, Kind::Block, Kind::Kwbegin]) {
            return true;
        }
        let first = *self.first_equal.entry((parent.id(), task)).or_insert(task);
        let candidate = match first.sibling_index() {
            Some(0) | None => parent.last_child(),
            Some(index) => parent.child(index - 1),
        };
        candidate
            .node()
            .is_some_and(|node| node.is(Kind::Send) && node.is_method("desc"))
    }
}

impl<'a> Cop<'a> for Desc<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_none()
            && !self.has_description(node)
            && task_name(node) != Some("default")
            && !PREREQUISITES.matches(node)
        {
            cx.offense(node, "Describe the task with `desc` method.");
        }
    }
}
