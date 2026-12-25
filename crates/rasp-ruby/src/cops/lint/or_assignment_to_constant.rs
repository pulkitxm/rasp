use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::OrAsgn],
    autocorrect: true,
    make: |_| Box::new(OrAssignmentToConstant),
    ..CopDef::new("Lint/OrAssignmentToConstant")
};

struct OrAssignmentToConstant;

const MSG: &str = "Avoid using or-assignment with constants.";

impl<'a> Cop<'a> for OrAssignmentToConstant {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(operator) = node
            .loc_operator()
            .filter(|_| node.lhs().is_some_and(|lhs| lhs.is(Kind::Casgn)))
        else {
            return;
        };
        cx.add(operator, MSG, |fix| {
            if !node.ancestors().any(Node::is_any_def) {
                fix.replace(operator, "=");
            }
        });
    }
}
