use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to"],
    make: |_| Box::new(IdenticalEqualityAssertion),
    ..CopDef::new("RSpec/IdenticalEqualityAssertion")
};

struct IdenticalEqualityAssertion;

fn expected_value(matcher: Node<'_>) -> Option<Node<'_>> {
    if is_own(matcher, &["eql", "eq", "be"]) {
        return only_argument(matcher);
    }
    let be = matcher
        .receiver()
        .filter(|be| is_own(*be, &["be"]) && !be.has_arguments());
    be.filter(|_| matcher.is(Kind::Send) && matcher.is_method("=="))?;
    only_argument(matcher)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    if only_argument(expect)? == expected_value(only_argument(node)?)? {
        let message =
            "Identical expressions on both sides of the equality may indicate a flawed test.";
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for IdenticalEqualityAssertion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
