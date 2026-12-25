use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock],
    min_ruby: 27,
    make: |_| Box::new(NumberedParameters),
    ..CopDef::new("Style/NumberedParameters")
};

struct NumberedParameters;

impl<'a> Cop<'a> for NumberedParameters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.is_style("disallow") {
            cx.offense(node, "Avoid using numbered parameters.");
        } else if node.is_multiline() {
            cx.offense(
                node,
                "Avoid using numbered parameters for multi-line blocks.",
            );
        }
    }
}
