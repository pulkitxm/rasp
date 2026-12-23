use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["not_to", "to_not"],
    autocorrect: true,
    make: |_| Box::new(NotToNot),
    ..CopDef::new("RSpec/NotToNot")
};

struct NotToNot;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let (style, current) = (cx.style(), node.method_name());
    if current == style {
        return None;
    }
    let selector = node.loc_selector()?;
    let message = format!("Prefer `{style}` over `{current}`.");
    cx.add(selector, message, |fix| fix.replace(selector, style));
    Some(())
}

impl<'a> Cop<'a> for NotToNot {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
