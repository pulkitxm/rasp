use rustc_hash::FxHashSet;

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
        if node.is_elsif() {
            return;
        }
        let mut previous = FxHashSet::default();
        let mut current = Some(node);
        while let Some(node) = current.filter(|node| node.is_if() || node.is_elsif()) {
            if let Some(condition) = node.condition()
                && !previous.insert(condition)
            {
                cx.offense(condition, "Duplicate `elsif` condition detected.");
            }
            current = node.else_branch();
        }
    }
}
