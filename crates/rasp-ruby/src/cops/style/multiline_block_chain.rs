use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    make: |_| Box::new(MultilineBlockChain),
    ..CopDef::new("Style/MultilineBlockChain")
};

struct MultilineBlockChain;

impl<'a> Cop<'a> for MultilineBlockChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node.send_node() else {
            return;
        };
        let previous = send
            .each_node()
            .filter(|call| call.is_call())
            .filter_map(Node::receiver)
            .find(|receiver| receiver.is_any_block() && receiver.is_multiline());
        if let Some(end) = previous.and_then(Node::loc_end) {
            let range = cx.range(end.begin_pos(), send.end_pos());
            cx.offense(range, "Avoid multi-line chains of blocks.");
        }
    }
}
