use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    make: |_| Box::new(EmptyExpression),
    ..CopDef::new("Lint/EmptyExpression")
};

struct EmptyExpression;

impl<'a> Cop<'a> for EmptyExpression {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.child_count() == 0 {
            cx.offense(node, "Avoid empty expressions.");
        }
    }
}
