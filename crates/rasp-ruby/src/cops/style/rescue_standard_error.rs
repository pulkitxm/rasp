use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    autocorrect: true,
    make: |_| Box::new(RescueStandardError),
    ..CopDef::new("Style/RescueStandardError")
};

struct RescueStandardError;

impl<'a> Cop<'a> for RescueStandardError {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(keyword) = node.loc_keyword().filter(|_| !is_rescue_modifier(cx, node)) else {
            return;
        };
        match node.node(0) {
            None if cx.is_style("explicit") => {
                let message = "Avoid rescuing without specifying an error class.";
                cx.add(keyword, message, |fix| {
                    fix.insert_after(keyword, " StandardError");
                });
            }
            Some(list) if cx.is_style("implicit") && list.is(Kind::Array) => {
                let is_standard_error = list.child_count() == 1
                    && list
                        .node(0)
                        .is_some_and(|error| error.is_global_const("StandardError"));
                if !is_standard_error {
                    return;
                }
                let range = keyword.join(list.range());
                let message = "Omit the error class when rescuing `StandardError` by itself.";
                cx.add(range, message, |fix| {
                    fix.remove(range.with_begin(keyword.end_pos()));
                });
            }
            _ => {}
        }
    }
}
