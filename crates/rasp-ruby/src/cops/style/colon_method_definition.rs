use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(ColonMethodDefinition),
    ..CopDef::new("Style/ColonMethodDefinition")
};

struct ColonMethodDefinition;

impl<'a> Cop<'a> for ColonMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(operator) = node.loc_operator().filter(|operator| operator.is("::")) {
            cx.add(
                operator,
                "Do not use `::` for defining class methods.",
                |fix| fix.replace(operator, "."),
            );
        }
    }
}
