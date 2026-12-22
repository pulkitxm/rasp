use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Float],
    make: |_| Box::new(FloatOutOfRange),
    ..CopDef::new("Lint/FloatOutOfRange")
};

struct FloatOutOfRange;

impl<'a> Cop<'a> for FloatOutOfRange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let has_digit = || node.source().contains(|c: char| matches!(c, '1'..='9'));
        if node
            .child(0)
            .float()
            .is_some_and(|value| value.is_infinite() || (value == 0.0 && has_digit()))
        {
            cx.offense(node, "Float out of range.");
        }
    }
}
