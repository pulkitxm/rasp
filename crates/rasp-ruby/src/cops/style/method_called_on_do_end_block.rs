use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    make: |_| Box::new(MethodCalledOnDoEndBlock),
    ..CopDef::new("Style/MethodCalledOnDoEndBlock")
};

struct MethodCalledOnDoEndBlock;

impl<'a> Cop<'a> for MethodCalledOnDoEndBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let end = node
            .receiver()
            .filter(|receiver| receiver.is_any_block() && receiver.is_keywords())
            .and_then(Node::loc_end);
        if let Some(end) = end
            && !node.is_block_literal()
        {
            cx.offense(
                end.with_end(node.end_pos()),
                "Avoid chaining a method call on a do...end block.",
            );
        }
    }
}
