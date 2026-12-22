use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    after: &[Kind::Begin],
    max_ruby: 25,
    make: |_| Box::new(UselessElseWithoutRescue),
    ..CopDef::new("Lint/UselessElseWithoutRescue")
};

struct UselessElseWithoutRescue;

impl<'a> Cop<'a> for UselessElseWithoutRescue {
    fn after_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.loc_is(LocKey::Begin, "else")
            && let Some(keyword) = node.loc_begin()
        {
            cx.offense(keyword, "`else` without `rescue` is useless.");
        }
    }
}
