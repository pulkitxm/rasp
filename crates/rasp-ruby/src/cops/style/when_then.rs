use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::When],
    autocorrect: true,
    make: |_| Box::new(WhenThen),
    ..CopDef::new("Style/WhenThen")
};

struct WhenThen;

impl<'a> Cop<'a> for WhenThen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_multiline() || node.is_then() || node.body().is_none() {
            return;
        }
        let Some(separator) = node.loc_begin() else {
            cx.abort();
            return;
        };
        let conditions: Vec<_> = node.conditions().into_iter().map(Node::source).collect();
        let conditions = conditions.join(", ");
        let message =
            format!("Do not use `when {conditions};`. Use `when {conditions} then` instead.");
        cx.add(separator, message, |fix| fix.replace(separator, " then"));
    }
}
