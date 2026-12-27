use crate::ast::Node;
use crate::kind::Kind;

crate::patterns! {
    TASK = r"(block (send _ {:task :namespace} ...) args _)";
    CLASS = r"{class module sclass (block (send (const {nil? cbase} {:Class :Module}) :new) args _)}";
}

pub(super) fn is_defined_by_task(node: Node<'_>) -> bool {
    let mut is_in_task = false;
    for ancestor in node.ancestors() {
        if CLASS.matches(ancestor) {
            return false;
        }
        is_in_task |= ancestor.is(Kind::Block) && TASK.matches(ancestor);
    }
    is_in_task
}
