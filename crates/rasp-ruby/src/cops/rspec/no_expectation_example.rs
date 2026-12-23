use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::{EXPECTATIONS, FOCUSED_EXAMPLES, Language, REGULAR_EXAMPLES};
use crate::cops::rspec::skip_or_pending::is_skipped_in_metadata;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    make: |cx| Box::new(NoExpectationExample(AllowedPatterns::new(cx))),
    ..CopDef::new("RSpec/NoExpectationExample")
};

struct NoExpectationExample(AllowedPatterns);

impl NoExpectationExample {
    fn is_expectation<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        is_own(node, &["pending", "skip"])
            || Language::of(cx).is_own_call(node, EXPECTATIONS)
            || (node.is(Kind::Send)
                && node.receiver().is_none()
                && self.0.matches(cx, node.method_name()))
    }
}

impl<'a> Cop<'a> for NoExpectationExample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(call) = node.send_node() else {
            return;
        };
        let language = Language::of(cx);
        if language.is_own_call(call, REGULAR_EXAMPLES.or(FOCUSED_EXAMPLES))
            && !is_skipped_in_metadata(call)
            && !node.each_node().any(|inner| self.is_expectation(cx, inner))
        {
            cx.offense(node, "No expectation found in this example.");
        }
    }
}
