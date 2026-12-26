use super::exploration::{is_test_class, test_cases};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(NoTestCases),
    ..CopDef::new("Minitest/NoTestCases")
};

struct NoTestCases;

impl<'a> Cop<'a> for NoTestCases {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_test_class(node) && test_cases(node).is_empty() {
            cx.offense(node, "Test class should have test cases.");
        }
    }
}
