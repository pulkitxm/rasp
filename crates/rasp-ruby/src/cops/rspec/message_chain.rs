use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["receive_message_chain", "stub_chain"],
    make: |_| Box::new(MessageChain),
    ..CopDef::new("RSpec/MessageChain")
};

struct MessageChain;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let message = format!("Avoid stubbing using `{}`.", node.method_name());
    cx.offense(node.loc_selector()?, message);
    Some(())
}

impl<'a> Cop<'a> for MessageChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
