use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::explicit_predicate::check_explicit;
use crate::cops::rspec::inflected_predicate::check_inflected;
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    methods: RUNNERS,
    autocorrect: true,
    make: |_| Box::new(PredicateMatcher),
    ..CopDef::new("RSpec/PredicateMatcher")
};

struct PredicateMatcher;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if cx.is_style("explicit") {
        check_explicit(node, cx);
    } else if node.is(Kind::Send) {
        check_inflected(node, cx);
    }
}

impl<'a> Cop<'a> for PredicateMatcher {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
