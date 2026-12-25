use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["lstrip", "rstrip"],
    autocorrect: true,
    make: |_| Box::new(Strip),
    ..CopDef::new("Style/Strip")
};

struct Strip;

impl<'a> Cop<'a> for Strip {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let other = if node.is_method("lstrip") {
            "rstrip"
        } else {
            "lstrip"
        };
        let first = node.receiver().filter(|receiver| {
            receiver.is_call()
                && receiver.is_method(other)
                && !receiver.has_arguments()
                && !node.has_arguments()
        });
        let Some(selector) = first.and_then(Node::loc_selector) else {
            return;
        };
        let range = selector.with_end(node.end_pos());
        let message = format!("Use `strip` instead of `{}`.", range.source());
        cx.add(range, message, |fix| fix.replace(range, "strip"));
    }
}
