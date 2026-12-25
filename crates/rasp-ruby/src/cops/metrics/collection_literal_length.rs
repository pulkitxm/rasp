use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash, Kind::Send, Kind::Array],
    methods: &["[]"],
    make: |_| Box::new(CollectionLiteralLength),
    ..CopDef::new("Metrics/CollectionLiteralLength")
};

struct CollectionLiteralLength;

impl<'a> Cop<'a> for CollectionLiteralLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let length = if !node.is(Kind::Send) {
            node.child_count()
        } else if node.receiver().is_some_and(|r| r.is_global_const("Set")) {
            node.arguments().len()
        } else {
            return;
        };
        if cx
            .config
            .int("Max")
            .is_some_and(|max| signed(length) >= max)
        {
            cx.offense(
                node,
                "Avoid hard coding large quantities of data in code. \
                 Prefer reading the data from an external source.",
            );
        }
    }
}
