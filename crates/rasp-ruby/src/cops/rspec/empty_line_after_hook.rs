use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::{are_consecutive_one_liners, check_empty_line_after};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterHook),
    ..CopDef::new("RSpec/EmptyLineAfterHook")
};

struct EmptyLineAfterHook;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_hook(node) {
        return;
    }
    let is_allowed = cx.config.truthy("AllowConsecutiveOneLiners")
        && are_consecutive_one_liners(node, |next| language.is_hook(next));
    if !is_allowed {
        check_empty_line_after(cx, node, "");
    }
}

impl<'a> Cop<'a> for EmptyLineAfterHook {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
