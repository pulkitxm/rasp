use super::task_scope::is_defined_by_task;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    make: |_| Box::new(MethodDefinitionInTask),
    ..CopDef::new("Rake/MethodDefinitionInTask")
};

const MESSAGE: &str =
    "Do not define a method in rake task, because it will be defined to the top level.";

struct MethodDefinitionInTask;

impl<'a> Cop<'a> for MethodDefinitionInTask {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_defined_by_task(node) {
            cx.offense(node, MESSAGE);
        }
    }
}
