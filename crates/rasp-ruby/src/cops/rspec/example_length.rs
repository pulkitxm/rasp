use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::shared::code_length::check_code_length;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(ExampleLength),
    ..CopDef::new("RSpec/ExampleLength")
};

struct ExampleLength;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if Language::of(cx).is_example(node) {
        check_code_length(cx, node, "Example");
    }
}

impl<'a> Cop<'a> for ExampleLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
