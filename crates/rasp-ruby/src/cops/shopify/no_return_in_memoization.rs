use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Ivasgn, Kind::OrAsgn, Kind::AndAsgn, Kind::OpAsgn],
    make: |_| Box::new(NoReturnInMemoization),
    ..CopDef::new("Lint/NoReturnInMemoization")
};

struct NoReturnInMemoization;

const MSG: &str =
    "Do not `return` in `begin..end` blocks in instance variable assignment contexts.";

impl<'a> Cop<'a> for NoReturnInMemoization {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::OpAsgn) && !node.node(0).is_some_and(|target| target.is(Kind::Ivasgn)) {
            return;
        }
        let mut end = 0;
        for block in node.each_node().filter(|inner| inner.is(Kind::Kwbegin)) {
            if block.begin_pos() < end {
                continue;
            }
            end = block.end_pos();
            for found in block.each_node().filter(|inner| inner.is(Kind::Return)) {
                cx.offense(found, MSG);
            }
        }
    }
}
