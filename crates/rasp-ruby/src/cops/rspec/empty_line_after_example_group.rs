use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::check_empty_line_after;
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterExampleGroup),
    ..CopDef::new("RSpec/EmptyLineAfterExampleGroup")
};

struct EmptyLineAfterExampleGroup;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if Language::of(cx).is_spec_group(node) {
        check_empty_line_after(cx, node, "");
    }
}

impl<'a> Cop<'a> for EmptyLineAfterExampleGroup {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
