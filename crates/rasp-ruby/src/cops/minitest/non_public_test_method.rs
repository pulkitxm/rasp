use super::exploration::{assertions, is_named_like_test, test_cases_of};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::visibility_help::is_non_public;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(NonPublicTestMethod),
    ..CopDef::new("Minitest/NonPublicTestMethod")
};

const MESSAGE: &str = "Non `public` test method detected. Make it `public` for it to run.";

struct NonPublicTestMethod;

impl<'a> Cop<'a> for NonPublicTestMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for test_case in test_cases_of(node, is_named_like_test) {
            if is_non_public(test_case) && !assertions(test_case).is_empty() {
                cx.offense(test_case, MESSAGE);
            }
        }
    }
}
