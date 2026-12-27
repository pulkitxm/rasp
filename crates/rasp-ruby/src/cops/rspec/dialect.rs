use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::is_rspec;
use crate::cops::shared::method_preference::preferred_methods;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |cx| Box::new(Dialect(preferred_methods(cx, &[]))),
    ..CopDef::new("RSpec/Dialect")
};

struct Dialect(HashMap<String, String>);

impl<'a> Cop<'a> for Dialect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let current = node.method_name();
        let Some(preferred) = self.0.get(current).filter(|_| is_rspec(node.receiver())) else {
            return;
        };
        let message = format!("Prefer `{preferred}` over `{current}`.");
        cx.add(node, message, |fix| {
            let is_a_name = !node.has_arguments() && node.block_node().is_none();
            if cx.keeps_code() && is_a_name {
                return;
            }
            if let Some(selector) = node.loc_selector() {
                fix.replace(selector, preferred);
            }
        });
    }
}
