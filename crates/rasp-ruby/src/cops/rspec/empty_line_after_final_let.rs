use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::check_empty_line_after;
use crate::cops::rspec::language::{INCLUDES, Language, SPEC_GROUPS};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterFinalLet),
    ..CopDef::new("RSpec/EmptyLineAfterFinalLet")
};

struct EmptyLineAfterFinalLet;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    let call = node.send_node()?;
    if language.is_rspec_call(call, SPEC_GROUPS.or(INCLUDES)) {
        let last = node
            .body()?
            .child_nodes()
            .rev()
            .find(|child| language.is_let(*child))?;
        check_empty_line_after(cx, last, "the last ");
    }
    Some(())
}

impl<'a> Cop<'a> for EmptyLineAfterFinalLet {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
