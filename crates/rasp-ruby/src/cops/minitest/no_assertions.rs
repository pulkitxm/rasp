use super::exploration::{is_assertion, is_test_class, test_cases};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(NoAssertions),
    ..CopDef::new("Minitest/NoAssertions")
};

struct NoAssertions;

impl<'a> Cop<'a> for NoAssertions {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_test_class(node) {
            return;
        }
        for test_case in test_cases(node) {
            let mut calls = test_case.descendants_of(&[Kind::Send]);
            if !calls.any(is_assertion) {
                let place = test_case.loc_name().unwrap_or_else(|| test_case.range());
                cx.offense(place, "Test case has no assertions.");
            }
        }
    }
}
