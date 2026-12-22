use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::method_preference::preferred_methods;
use crate::kind::Kind;
use std::collections::HashMap;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    autocorrect: true,
    make: |cx| Box::new(StringMethods(preferred_methods(cx, &["to_sym"]))),
    ..CopDef::new("Style/StringMethods")
};

struct StringMethods(HashMap<String, String>);

impl<'a> Cop<'a> for StringMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let current = node.method_name();
        if let (Some(preferred), Some(selector)) = (self.0.get(current), node.loc_selector()) {
            let message = format!("Prefer `{preferred}` over `{current}`.");
            cx.add(selector, message, |fix| fix.replace(selector, preferred));
        }
    }
}
