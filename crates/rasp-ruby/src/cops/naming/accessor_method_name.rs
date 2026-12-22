use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |_| Box::new(AccessorMethodName),
    ..CopDef::new("Naming/AccessorMethodName")
};

struct AccessorMethodName;

impl<'a> Cop<'a> for AccessorMethodName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.method_name();
        if name.ends_with(['!', '?', '=']) {
            return;
        }
        let arguments = node.arguments();
        let message = if name.starts_with("get_") && arguments.is_empty() {
            "Do not prefix reader method names with `get_`."
        } else if name.starts_with("set_") && matches!(*arguments, [only] if only.is(Kind::Arg)) {
            "Do not prefix writer method names with `set_`."
        } else {
            return;
        };
        if let Some(range) = node.loc_name() {
            cx.offense(range, message);
        }
    }
}
