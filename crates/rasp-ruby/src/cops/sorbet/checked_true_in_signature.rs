use super::signature::is_signature;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(CheckedTrueInSignature),
    ..CopDef::new("Sorbet/CheckedTrueInSignature")
};

crate::patterns! {
    CHECKED = r"(send _ :checked (true))";
}

const MESSAGE: &str = "Using `checked(true)` in a method signature definition is not allowed. `checked(true)` is \
     the default behavior for modules/classes with runtime checks enabled. To enable typechecking \
     at runtime for this module, regardless of global settings, \
     `include(WaffleCone::RuntimeChecks)` to this module and set other methods to \
     `checked(false)`.";

struct CheckedTrueInSignature;

impl<'a> Cop<'a> for CheckedTrueInSignature {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_signature(node) {
            return;
        }
        let checked = node.each_node().find(|call| CHECKED.matches(*call));
        if let Some((selector, call)) = checked.and_then(|call| Some((call.loc_selector()?, call)))
        {
            let end = call.loc_end().map_or(call.end_pos(), |end| end.end_pos());
            cx.offense(selector.with_end(end), MESSAGE);
        }
    }
}
