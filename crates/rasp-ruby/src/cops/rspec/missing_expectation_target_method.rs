use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["expect", "is_expected"],
    make: |_| Box::new(MissingExpectationTargetMethod),
    ..CopDef::new("RSpec/MissingExpectationTargetMethod")
};

struct MissingExpectationTargetMethod;

fn is_expect(node: Node<'_>) -> bool {
    is_own(node, &["expect"]) || (is_own(node, &["is_expected"]) && !node.has_arguments())
}

fn is_expectation_target(node: Node<'_>) -> bool {
    if node.is(Kind::Block) {
        return node.arguments().is_empty() && node.send_node().is_some_and(is_expect);
    }
    is_expect(node)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let parent = node.parent()?;
    let call = if parent.is(Kind::Block) {
        parent.parent()?
    } else {
        parent
    };
    let is_target = call.is(Kind::Send) && call.receiver().is_some_and(is_expectation_target);
    if is_target && !call.is_method_in(RUNNERS) {
        let message = "Use `.to`, `.not_to` or `.to_not` to set an expectation.";
        cx.offense(call.loc_selector()?, message);
    }
    Some(())
}

impl<'a> Cop<'a> for MissingExpectationTargetMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
