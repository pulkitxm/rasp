use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::{are_consecutive_one_liners, check_empty_line_after};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterExample),
    ..CopDef::new("RSpec/EmptyLineAfterExample")
};

struct EmptyLineAfterExample;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example(node) {
        return;
    }
    let is_allowed = cx.config.truthy("AllowConsecutiveOneLiners")
        && are_consecutive_one_liners(node, |next| language.is_example(next));
    if !is_allowed {
        check_empty_line_after(cx, node, "");
    }
}

impl<'a> Cop<'a> for EmptyLineAfterExample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
