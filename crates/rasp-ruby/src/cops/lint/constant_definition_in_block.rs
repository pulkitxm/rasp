use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn, Kind::Class, Kind::Module],
    make: |_| Box::new(ConstantDefinitionInBlock),
    ..CopDef::new("Lint/ConstantDefinitionInBlock")
};

struct ConstantDefinitionInBlock;

fn is_defined_in_block(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_any_block()
            || (parent.is(Kind::Begin) && parent.parent().is_some_and(Node::is_any_block))
    })
}

impl<'a> Cop<'a> for ConstantDefinitionInBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if (node.is(Kind::Casgn) && node.namespace().is_some()) || !is_defined_in_block(node) {
            return;
        }
        let block = node.ancestors().find(|ancestor| ancestor.is_any_block());
        if block.is_some_and(|block| !is_allowed_method(cx.config, block.method_name())) {
            cx.offense(node, "Do not define constants this way within a block.");
        }
    }
}
