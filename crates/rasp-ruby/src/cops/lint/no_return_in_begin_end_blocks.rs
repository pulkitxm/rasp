use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::OrAsgn,
        Kind::Casgn,
        Kind::OpAsgn,
    ],
    make: |_| Box::new(NoReturnInBeginEndBlocks),
    ..CopDef::new("Lint/NoReturnInBeginEndBlocks")
};

struct NoReturnInBeginEndBlocks;

const MSG: &str = "Do not `return` in `begin..end` blocks in assignment contexts.";

fn returns_from_inner_scope(node: Node<'_>, block: Node<'_>) -> bool {
    node.ancestors()
        .take_while(|ancestor| *ancestor != block)
        .any(|ancestor| {
            ancestor.is_any_def() || (ancestor.is_any_block() && ancestor.is_method("lambda"))
        })
}

impl<'a> Cop<'a> for NoReturnInBeginEndBlocks {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for block in node.each_node().filter(|n| n.is(Kind::Kwbegin)) {
            for found in block.each_node().filter(|n| n.is(Kind::Return)) {
                if !returns_from_inner_scope(found, block) {
                    cx.offense(found, MSG);
                }
            }
        }
    }
}
