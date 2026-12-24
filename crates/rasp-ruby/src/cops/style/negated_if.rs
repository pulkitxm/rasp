use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::negative_conditional::{check_negative_conditional, is_accepted_form};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(NegatedIf),
    ..CopDef::new("Style/NegatedIf")
};

struct NegatedIf;

impl<'a> Cop<'a> for NegatedIf {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_if() && !is_accepted_form(cx, node) {
            check_negative_conditional(cx, node);
        }
    }
}
