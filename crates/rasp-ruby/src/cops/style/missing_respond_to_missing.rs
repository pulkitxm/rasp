use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |_| Box::new(MissingRespondToMissing),
    ..CopDef::new("Style/MissingRespondToMissing")
};

struct MissingRespondToMissing;

fn enclosing_scope(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestor_of(&[Kind::Class, Kind::Module, Kind::Sclass])
}

fn is_respond_to_missing_defined(node: Node<'_>) -> bool {
    let scope = enclosing_scope(node);
    scope.or_else(|| node.parent()).is_some_and(|root| {
        root.descendants().any(|other| {
            other.is(node.kind())
                && other.is_method("respond_to_missing?")
                && enclosing_scope(other).map(Node::id) == scope.map(Node::id)
        })
    })
}

impl<'a> Cop<'a> for MissingRespondToMissing {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_method("method_missing") && !is_respond_to_missing_defined(node) {
            let message = "When using `method_missing`, define `respond_to_missing?`.";
            cx.offense(node, message);
        }
    }
}
