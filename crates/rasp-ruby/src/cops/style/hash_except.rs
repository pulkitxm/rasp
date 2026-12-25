use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_subset::{Subset, check_hash_subset};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["reject", "select", "filter"],
    min_ruby: 30,
    autocorrect: true,
    make: |_| Box::new(HashExcept),
    ..CopDef::new("Style/HashExcept")
};

struct HashExcept;

impl<'a> Cop<'a> for HashExcept {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_hash_subset(cx, node, Subset::Except);
    }
}
