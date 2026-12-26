use super::exploration::is_test_case;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ReturnInTestMethod),
    ..CopDef::new("Minitest/ReturnInTestMethod")
};

struct ReturnInTestMethod;

impl<'a> Cop<'a> for ReturnInTestMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_block = node.ancestors().any(Node::is_any_block);
        if !is_in_block && node.ancestors().any(is_test_case) {
            cx.add(node, "Use `skip` instead of `return`.", |fix| {
                let method = node.ancestor_of(&[Kind::Def, Kind::Defs]);
                if node.child_count() == 0 && method.is_some_and(is_test_case) {
                    fix.replace(node, "skip");
                }
            });
        }
    }
}
