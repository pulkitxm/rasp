use super::assertion::{is_correcting, replace_assertion};
use super::rbs_type::rbs_type;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["cast"],
    autocorrect: true,
    make: |_| Box::new(ForbidTCast),
    ..CopDef::new("Sorbet/ForbidTCast")
};

crate::patterns! {
    ASSERTION = r"(send (const nil? :T) :cast _ _)";
}

struct ForbidTCast;

impl<'a> Cop<'a> for ForbidTCast {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ASSERTION.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.cast`.", |fix| {
            if let (Some(value), Some(kind)) = (node.first_argument(), node.last_argument())
                && is_correcting(cx)
                && !ASSERTION.matches(value)
                && let Some(kind) = rbs_type(kind)
            {
                replace_assertion(cx, fix, node, value, &format!("as {kind}"));
            }
        });
    }
}
