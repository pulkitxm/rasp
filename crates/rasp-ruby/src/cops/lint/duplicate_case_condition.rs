use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use std::collections::HashSet;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    make: |_| Box::new(DuplicateCaseCondition),
    ..CopDef::new("Lint/DuplicateCaseCondition")
};

struct DuplicateCaseCondition;

impl<'a> Cop<'a> for DuplicateCaseCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut previous = HashSet::new();
        for condition in node.when_branches().into_iter().flat_map(Node::conditions) {
            if !previous.insert(condition) {
                cx.offense(condition, "Duplicate `when` condition detected.");
            }
        }
    }
}
