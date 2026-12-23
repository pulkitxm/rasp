use crate::ast::Node;
use crate::cop::{Cop, Cx};

pub(super) struct ForbiddenCall {
    pub(super) is_forbidden: fn(Node<'_>) -> bool,
    pub(super) message: fn(Node<'_>) -> String,
}

impl<'a> Cop<'a> for ForbiddenCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if (self.is_forbidden)(node) {
            cx.offense(node, (self.message)(node));
        }
    }
}
