use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Ensure],
    make: |_| Box::new(EnsureReturn),
    ..CopDef::new("Lint/EnsureReturn")
};

struct EnsureReturn;

fn is_from_inner_scope<'a>(node: Node<'a>, ensure: Node<'a>) -> bool {
    node.ancestors()
        .take_while(|ancestor| !ancestor.same(ensure))
        .any(|ancestor| ancestor.is_any_def() || ancestor.is_lambda())
}

impl<'a> Cop<'a> for EnsureReturn {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for inner in node.node(1).into_iter().flat_map(Node::each_node) {
            if inner.is(Kind::Return) && !is_from_inner_scope(inner, node) {
                cx.offense(inner, "Do not return from an `ensure` block.");
            }
        }
    }
}
