use super::definitions::Definitions;
use super::task_name;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["task"],
    make: |_| Box::new(DuplicateTask::default()),
    ..CopDef::new("Rake/DuplicateTask")
};

#[derive(Default)]
struct DuplicateTask {
    definitions: Definitions,
}

impl<'a> Cop<'a> for DuplicateTask {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = task_name(node).filter(|_| node.receiver().is_none());
        if name.is_some() {
            self.definitions.check(node, cx, "Task", name);
        }
    }
}
