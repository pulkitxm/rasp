use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    make: |_| Box::new(OpenStruct),
    ..CopDef::new("Performance/OpenStruct")
};

crate::patterns! {
    NEW = r"(send (const {nil? cbase} :OpenStruct) :new ...)";
}

struct OpenStruct;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if NEW.matches(node) {
        let message = "Consider using `Struct` over `OpenStruct` to optimize the performance.";
        cx.offense(node.loc_selector()?, message);
    }
    Some(())
}

impl<'a> Cop<'a> for OpenStruct {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
