use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(UnspecifiedException),
    ..CopDef::new("Minitest/UnspecifiedException")
};

struct UnspecifiedException;

impl<'a> Cop<'a> for UnspecifiedException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let call = node
            .send_node()
            .filter(|call| call.is_method("assert_raises"));
        let is_unspecified = |call: &Node<'_>| match call.arguments()[..] {
            [] => true,
            [only] => only.is(Kind::Str),
            _ => false,
        };
        if let Some(call) = call.filter(is_unspecified) {
            cx.offense(call, "Specify the exception being captured.");
        }
    }
}
