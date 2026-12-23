use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["raise_exception", "raise_error"],
    make: |_| Box::new(UnspecifiedException),
    ..CopDef::new("RSpec/UnspecifiedException")
};

struct UnspecifiedException;

fn is_block_expectation(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("to")
        && node.receiver().is_some_and(|block| {
            block.is(Kind::Block)
                && block
                    .send_node()
                    .is_some_and(|call| is_own(call, &["expect"]) && !call.has_arguments())
        })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if node.has_arguments() || node.is_block_literal() {
        return None;
    }
    let expectation = node
        .ancestors()
        .take_while(|outer| !outer.is(Kind::Block))
        .find(|outer| is_block_expectation(*outer))?;
    let has_parameters = expectation
        .block_node()
        .is_some_and(|block| block.has_arguments());
    if !has_parameters {
        cx.offense(node, "Specify the exception being captured");
    }
    Some(())
}

impl<'a> Cop<'a> for UnspecifiedException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
