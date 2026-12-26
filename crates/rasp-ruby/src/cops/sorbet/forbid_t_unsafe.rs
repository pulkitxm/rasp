use super::assertion::replace_assertion;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["unsafe"],
    autocorrect: true,
    make: |_| Box::new(ForbidTUnsafe),
    ..CopDef::new("Sorbet/ForbidTUnsafe")
};

crate::patterns! {
    ASSERTION = r"(send (const nil? :T) :unsafe _)";
}

struct ForbidTUnsafe;

impl<'a> Cop<'a> for ForbidTUnsafe {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ASSERTION.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.unsafe`.", |fix| {
            if let Some(value) = node.first_argument() {
                replace_assertion(cx, fix, node, value, "as untyped");
            }
        });
    }
}
