use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "!="],
    autocorrect: true,
    make: |_| Box::new(IdentityComparison),
    ..CopDef::new("Lint/IdentityComparison")
};

struct IdentityComparison;

fn is_object_id(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method("object_id") && !node.has_arguments()
}

impl<'a> Cop<'a> for IdentityComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(left), &[right]) = (node.receiver(), node.arguments().as_slice()) else {
            return;
        };
        if !is_object_id(left) || !is_object_id(right) {
            return;
        }
        let method = node.method_name();
        let bang = if method == "==" { "" } else { "!" };
        let message =
            format!("Use `{bang}equal?` instead of `{method}` when comparing `object_id`.");
        cx.add(node, message, |fix| {
            let (Some(receiver), Some(argument)) = (left.receiver(), right.receiver()) else {
                return cx.abort();
            };
            fix.replace(
                node,
                format!("{bang}{}.equal?({})", receiver.source(), argument.source()),
            );
        });
    }
}
