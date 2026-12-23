use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{EXPECTATIONS, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    make: |_| Box::new(ExpectInHook),
    ..CopDef::new("RSpec/ExpectInHook")
};

struct ExpectInHook;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_hook(node) {
        return None;
    }
    let hook = node.method_name();
    for expect in node.body()?.each_node() {
        if language.is_own_call(expect, EXPECTATIONS) {
            let message = format!("Do not use `{}` in `{hook}` hook", expect.method_name());
            cx.offense(expect.loc_selector()?, message);
        }
    }
    Some(())
}

impl<'a> Cop<'a> for ExpectInHook {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
