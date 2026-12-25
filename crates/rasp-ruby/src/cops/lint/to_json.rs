use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(ToJson),
    ..CopDef::new("Lint/ToJSON")
};

struct ToJson;

impl<'a> Cop<'a> for ToJson {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_method("to_json") || node.has_arguments() {
            return;
        }
        let message =
            "`#to_json` requires an optional argument to be parsable via JSON.generate(obj).";
        cx.add(node, message, |fix| {
            if let Some(parenthesis) = node.args_node().and_then(Node::loc_begin) {
                fix.insert_after(parenthesis, "*_args");
            } else if let Some(name) = node.loc_name() {
                fix.insert_after(name, "(*_args)");
            }
        });
    }
}
