use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    autocorrect: true,
    incompatible: &[
        "Naming/RescuedExceptionsVariableName",
        "Style/RescueStandardError",
    ],
    make: |_| Box::new(ConstantOverwrittenInRescue),
    ..CopDef::new("Lint/ConstantOverwrittenInRescue")
};

struct ConstantOverwrittenInRescue;

impl<'a> Cop<'a> for ConstantOverwrittenInRescue {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(constant) = node
            .node(1)
            .filter(|n| n.is(Kind::Casgn) && n.child_count() == 2)
            .filter(|_| node.child(0).is_none() && node.child(2).is_none())
        else {
            return;
        };
        let (Some(keyword), Some(assoc)) = (node.loc_keyword(), node.loc(LocKey::Assoc)) else {
            return;
        };
        let message = format!("`{}` is overwritten by `rescue =>`.", constant.source());
        cx.add(assoc, message, |fix| {
            fix.remove(cx.range(keyword.end_pos(), assoc.end_pos()));
        });
    }
}
