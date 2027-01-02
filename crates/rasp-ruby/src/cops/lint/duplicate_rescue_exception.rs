use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use rustc_hash::FxHashSet;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Rescue],
    make: |_| Box::new(DuplicateRescueException),
    ..CopDef::new("Lint/DuplicateRescueException")
};

struct DuplicateRescueException;

impl<'a> Cop<'a> for DuplicateRescueException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut previous = FxHashSet::default();
        for exception in node
            .resbody_branches()
            .into_iter()
            .flat_map(Node::exceptions)
        {
            if !previous.insert(exception) {
                cx.offense(exception, "Duplicate `rescue` exception detected.");
            }
        }
    }
}
