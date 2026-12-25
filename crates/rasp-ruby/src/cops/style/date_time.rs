use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(DateTime),
    ..CopDef::new("Style/DateTime")
};

struct DateTime;

fn is_historic(node: Node<'_>) -> bool {
    let is_date_constant = |node: Node<'_>| {
        node.is(Kind::Const)
            && node
                .namespace()
                .is_some_and(|space| space.is_global_const("Date"))
    };
    matches!(node.arguments().as_slice(), [_, start] if is_date_constant(*start))
}

impl<'a> Cop<'a> for DateTime {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver() else {
            return;
        };
        let is_coercion = node.is_method("to_datetime") && node.child_count() == 2;
        let is_date_time = receiver.is_global_const("DateTime");
        if !(is_date_time || (is_coercion && !cx.config.truthy("AllowCoercion")))
            || is_historic(node)
        {
            return;
        }
        if is_coercion {
            cx.add(node, "Do not use `#to_datetime`.", |_| {});
        } else if let Some(name) = receiver.loc_name() {
            cx.add(node, "Prefer `Time` over `DateTime`.", |fix| {
                fix.replace(name, "Time");
            });
        }
    }
}
