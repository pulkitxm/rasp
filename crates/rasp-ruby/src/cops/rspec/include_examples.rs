use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include_examples"],
    autocorrect: true,
    make: |_| Box::new(IncludeExamples),
    ..CopDef::new("RSpec/IncludeExamples")
};

struct IncludeExamples;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let selector = node.loc_selector()?;
    let message = "Prefer `it_behaves_like` over `include_examples`.";
    cx.add(selector, message, |fix| {
        fix.replace(selector, "it_behaves_like")
    });
    Some(())
}

impl<'a> Cop<'a> for IncludeExamples {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
