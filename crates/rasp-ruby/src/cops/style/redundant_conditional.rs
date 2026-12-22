use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(RedundantConditional),
    ..CopDef::new("Style/RedundantConditional")
};

struct RedundantConditional;

impl<'a> Cop<'a> for RedundantConditional {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(condition), Some(first), Some(second)) =
            (node.condition(), node.node(1), node.node(2))
        else {
            return;
        };
        if node.is_modifier_form()
            || !condition.is(Kind::Send)
            || condition.child_count() != 3
            || !condition.is_comparison_method()
        {
            return;
        }
        let mut expression = match (first.kind(), second.kind()) {
            (Kind::True, Kind::False) => condition.source().to_owned(),
            (Kind::False, Kind::True) => format!("!({})", condition.source()),
            _ => return,
        };
        let mut line_break = "";
        if node.is_elsif() {
            expression = format!("else\n{}{expression}", cx.indentation(node));
            line_break = "\n";
        }
        let message = format!(
            "This conditional expression can just be replaced by `{line_break}{expression}`."
        );
        cx.add(node, message, |fix| fix.replace(node, &expression));
    }
}
