use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["key?", "has_key?", "fetch", "[]", "[]="],
    make: |_| Box::new(HashCompareByIdentity),
    ..CopDef::new("Lint/HashCompareByIdentity")
};

struct HashCompareByIdentity;

impl<'a> Cop<'a> for HashCompareByIdentity {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.first_argument().is_some_and(|key| {
            key.is(Kind::Send) && key.is_method("object_id") && !key.has_arguments()
        }) {
            cx.offense(
                node,
                "Use `Hash#compare_by_identity` instead of using `object_id` for keys.",
            );
        }
    }
}
