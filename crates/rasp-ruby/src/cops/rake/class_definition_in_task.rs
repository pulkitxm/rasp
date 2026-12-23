use super::task_scope::is_defined_by_task;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class, Kind::Module],
    make: |_| Box::new(ClassDefinitionInTask),
    ..CopDef::new("Rake/ClassDefinitionInTask")
};

struct ClassDefinitionInTask;

impl<'a> Cop<'a> for ClassDefinitionInTask {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_defined_by_task(node) {
            let kind = node.kind().name();
            let message = format!(
                "Do not define a {kind} in rake task, because it will be defined to the top level."
            );
            cx.offense(node, message);
        }
    }
}
