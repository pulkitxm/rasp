use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_subset::{Subset, check_hash_subset};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["reject", "select", "filter"],
    min_ruby: 25,
    autocorrect: true,
    make: |_| Box::new(HashSlice),
    ..CopDef::new("Style/HashSlice")
};

struct HashSlice;

impl<'a> Cop<'a> for HashSlice {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_hash_subset(cx, node, Subset::Slice);
    }
}
