use super::signature::is_signature;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(RuntimeOnFailureDependsOnChecked),
    ..CopDef::new("Sorbet/RuntimeOnFailureDependsOnChecked")
};

crate::patterns! {
    ON_FAILURE = r"(send _ :on_failure ...)";
    CHECKED = r"(send _ :checked (sym {:tests :always}))";
}

const MESSAGE: &str = "To use .on_failure you must additionally call .checked(:tests) or \
                       .checked(:always), otherwise, the .on_failure has no effect.";

struct RuntimeOnFailureDependsOnChecked;

impl<'a> Cop<'a> for RuntimeOnFailureDependsOnChecked {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_signature(node)
            && node.descendants().any(|call| ON_FAILURE.matches(call))
            && !node.descendants().any(|call| CHECKED.matches(call))
        {
            cx.offense(node, MESSAGE);
        }
    }
}
