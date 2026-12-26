use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(AssertRaisesCompoundBody),
    ..CopDef::new("Minitest/AssertRaisesCompoundBody")
};

struct AssertRaisesCompoundBody;

impl<'a> Cop<'a> for AssertRaisesCompoundBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_compound = |body: Node<'_>| body.is(Kind::Begin) && body.child_count() > 1;
        if node.is_method("assert_raises") && node.body().is_some_and(is_compound) {
            let message = "Reduce `assert_raises` block body to contain only the raising code.";
            cx.offense(node, message);
        }
    }
}
