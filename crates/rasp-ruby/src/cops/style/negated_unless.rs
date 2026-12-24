use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::negative_conditional::{check_negative_conditional, is_accepted_form};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(NegatedUnless),
    ..CopDef::new("Style/NegatedUnless")
};

struct NegatedUnless;

impl<'a> Cop<'a> for NegatedUnless {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_unless() && !is_accepted_form(cx, node) {
            check_negative_conditional(cx, node);
        }
    }
}
