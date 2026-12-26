use std::collections::HashSet;

use super::exploration::{assertions, is_test_case};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Gvasgn],
    make: |_| Box::new(AssertOutput::default()),
    ..CopDef::new("Minitest/AssertOutput")
};

#[derive(Default)]
struct AssertOutput<'a> {
    checked: HashSet<(u32, &'a str)>,
}

fn reads(assertion: Node<'_>, name: &str) -> bool {
    assertion
        .descendants_of(&[Kind::Gvar])
        .any(|variable| variable.sym(0) == Some(name))
}

impl<'a> Cop<'a> for AssertOutput<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let output = node
            .sym(0)
            .filter(|name| ["$stdout", "$stderr"].contains(name));
        let test_case = node.ancestors().find(|ancestor| is_test_case(*ancestor));
        let Some((name, test_case)) = output.zip(test_case) else {
            return;
        };
        if !self.checked.insert((test_case.id(), name)) {
            return;
        }
        for assertion in assertions(test_case) {
            if reads(assertion, name) {
                let message = format!("Use `assert_output` instead of mutating {name}.");
                cx.offense(assertion, message);
            }
        }
    }
}
