use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::BlockPass],
    make: |_| Box::new(MethodObjectAsBlock),
    ..CopDef::new("Performance/MethodObjectAsBlock")
};

crate::patterns! {
    METHOD = r"(send _ :method sym)";
}

struct MethodObjectAsBlock;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_argument = node.parent().is_some_and(|parent| parent.is(Kind::Send));
    if is_argument && METHOD.matches(node.node(0)?) {
        let message = "Use block explicitly instead of block-passing a method object.";
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for MethodObjectAsBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
