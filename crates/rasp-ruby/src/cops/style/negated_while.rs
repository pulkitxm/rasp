use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::negative_conditional::check_negative_conditional;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::While, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(NegatedWhile),
    ..CopDef::new("Style/NegatedWhile")
};

struct NegatedWhile;

impl<'a> Cop<'a> for NegatedWhile {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_negative_conditional(cx, node);
    }
}
