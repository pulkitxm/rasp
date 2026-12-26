use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::check_empty_line_after;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::is_inside_example_group;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterSubject),
    ..CopDef::new("RSpec/EmptyLineAfterSubject")
};

struct EmptyLineAfterSubject;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if language.is_subject(node) && is_inside_example_group(language, node) {
        check_empty_line_after(cx, node, "");
    }
}

impl<'a> Cop<'a> for EmptyLineAfterSubject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
