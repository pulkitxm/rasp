use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::duplication::consecutive_duplicates;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    make: |_| Box::new(DuplicateHashKey),
    ..CopDef::new("Lint/DuplicateHashKey")
};

struct DuplicateHashKey;

impl<'a> Cop<'a> for DuplicateHashKey {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let keys = node
            .pairs()
            .into_iter()
            .filter_map(Node::key)
            .filter(|key| key.is_recursive_basic_literal() || key.is(Kind::Const));
        for key in consecutive_duplicates(keys) {
            cx.offense(key, "Duplicated key in hash literal.");
        }
    }
}
