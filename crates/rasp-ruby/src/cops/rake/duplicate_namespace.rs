use super::definitions::Definitions;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["namespace"],
    make: |_| Box::new(DuplicateNamespace::default()),
    ..CopDef::new("Rake/DuplicateNamespace")
};

#[derive(Default)]
struct DuplicateNamespace {
    definitions: Definitions,
}

impl<'a> Cop<'a> for DuplicateNamespace {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_none() {
            self.definitions.check(node, cx, "Namespace", None);
        }
    }
}
