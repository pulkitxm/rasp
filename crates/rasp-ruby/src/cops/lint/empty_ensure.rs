use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Ensure],
    autocorrect: true,
    make: |_| Box::new(EmptyEnsure),
    ..CopDef::new("Lint/EmptyEnsure")
};

struct EmptyEnsure;

impl<'a> Cop<'a> for EmptyEnsure {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(keyword) = node.loc_keyword().filter(|_| node.node(1).is_none()) {
            cx.add(keyword, "Empty `ensure` block detected.", |fix| {
                fix.remove(keyword);
            });
        }
    }
}
