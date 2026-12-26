use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "any_instance",
        "allow_any_instance_of",
        "expect_any_instance_of",
    ],
    make: |_| Box::new(AnyInstance),
    ..CopDef::new("RSpec/AnyInstance")
};

struct AnyInstance;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let message = format!("Avoid stubbing using `{}`.", node.method_name());
    cx.offense(node, message);
}

impl<'a> Cop<'a> for AnyInstance {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
