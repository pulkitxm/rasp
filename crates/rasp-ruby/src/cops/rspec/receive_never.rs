use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_stub, is_own, is_plain_stub, is_static_call, range_from_dot};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["never"],
    autocorrect: true,
    make: |_| Box::new(ReceiveNever),
    ..CopDef::new("RSpec/ReceiveNever")
};

struct ReceiveNever;

fn is_expectation(node: Node<'_>) -> bool {
    let Some(actual) = node
        .receiver()
        .filter(|_| node.is(Kind::Send) && node.is_method("to"))
    else {
        return false;
    };
    if let Some(call) = actual.send_node() {
        return actual.is(Kind::Block)
            && is_static_call(call, &["expect"])
            && !call.has_arguments();
    }
    is_static_call(actual, &["expect", "expect_any_instance_of"])
        || (is_own(actual, &["is_expected"]) && !actual.has_arguments())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !has_stub(node) || !node.ancestors().any(is_expectation) {
        return None;
    }
    let selector = node.loc_selector()?;
    cx.add(
        selector,
        "Use `not_to receive` instead of `never`.",
        |fix| {
            if cx.keeps_code() && !node.receiver().is_some_and(is_plain_stub) {
                return;
            }
            let runner = node
                .parent()
                .filter(|parent| is_expectation(*parent) && node.end_pos() == selector.end_pos())
                .and_then(Node::loc_selector);
            if let (Some(runner), Some(range)) = (runner, range_from_dot(node)) {
                fix.replace(runner, "not_to");
                fix.remove(range);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for ReceiveNever {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
