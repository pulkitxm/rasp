use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["it_behaves_like", "it_should_behave_like"],
    autocorrect: true,
    make: |_| Box::new(ItBehavesLike),
    ..CopDef::new("RSpec/ItBehavesLike")
};

struct ItBehavesLike;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let (style, current) = (cx.style(), node.method_name());
    if current == style {
        return None;
    }
    let selector = node.loc_selector()?;
    let message =
        format!("Prefer `{style}` over `{current}` when including examples in a nested context.");
    cx.add(node, message, |fix| fix.replace(selector, style));
    Some(())
}

impl<'a> Cop<'a> for ItBehavesLike {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
