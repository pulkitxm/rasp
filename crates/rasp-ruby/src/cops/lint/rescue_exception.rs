use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    make: |_| Box::new(RescueException),
    ..CopDef::new("Lint/RescueException")
};

struct RescueException;

const MSG: &str =
    "Avoid rescuing the `Exception` class. Perhaps you meant to rescue `StandardError`?";

impl<'a> Cop<'a> for RescueException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let rescues_exception = node
            .exceptions()
            .into_iter()
            .any(|exception| exception.const_name().as_deref() == Some("Exception"));
        if rescues_exception {
            cx.offense(node, MSG);
        }
    }
}
