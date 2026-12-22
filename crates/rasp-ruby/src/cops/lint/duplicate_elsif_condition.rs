use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    make: |_| Box::new(DuplicateElsifCondition),
    ..CopDef::new("Lint/DuplicateElsifCondition")
};

struct DuplicateElsifCondition;

impl<'a> Cop<'a> for DuplicateElsifCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut previous: Vec<Node<'a>> = Vec::new();
        let mut current = Some(node);
        while let Some(node) = current.filter(|node| node.is_if() || node.is_elsif()) {
            if let Some(condition) = node.condition() {
                if previous.contains(&condition) {
                    cx.offense(condition, "Duplicate `elsif` condition detected.");
                }
                previous.push(condition);
            }
            current = node.else_branch();
        }
    }
}
