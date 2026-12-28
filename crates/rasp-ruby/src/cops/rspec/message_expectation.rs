use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_stub, is_own, only_argument};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to"],
    make: |_| Box::new(MessageExpectation),
    ..CopDef::new("RSpec/MessageExpectation")
};

struct MessageExpectation;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expectation = node
        .receiver()
        .filter(|call| is_own(*call, &["expect", "allow"]) && !call.is_method(cx.style()))?;
    if has_stub(only_argument(node)?) {
        let message = format!("Prefer `{}` for setting message expectations.", cx.style());
        cx.offense(expectation.loc_selector()?, message);
    }
    Some(())
}

impl<'a> Cop<'a> for MessageExpectation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
