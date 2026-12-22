use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Class],
    make: |_| Box::new(EmptyClass),
    ..CopDef::new("Lint/EmptyClass")
};

struct EmptyClass;

impl<'a> Cop<'a> for EmptyClass {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.body().is_some() || (cx.config.truthy("AllowComments") && cx.contains_comment(node))
        {
            return;
        }
        if node.is(Kind::Sclass) {
            cx.offense(node, "Empty metaclass detected.");
        } else if node.child(1).is_none() {
            cx.offense(node, "Empty class detected.");
        }
    }
}
