use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Eflipflop, Kind::Iflipflop],
    make: |_| Box::new(FlipFlop),
    ..CopDef::new("Lint/FlipFlop")
};

struct FlipFlop;

impl<'a> Cop<'a> for FlipFlop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        cx.offense(node, "Avoid the use of flip-flop operators.");
    }
}
