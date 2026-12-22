use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EachForSimpleLoop),
    ..CopDef::new("Style/EachForSimpleLoop")
};

struct EachForSimpleLoop;

const MSG: &str = "Use `Integer#times` for a simple loop which iterates a fixed number of times.";

fn each_range(node: Node<'_>) -> Option<(Node<'_>, i128)> {
    let send = node.send_node().filter(|send| {
        send.is_call()
            && send.child_count() == 2
            && send.is_method("each")
            && node.args_node().is_some_and(|args| args.child_count() == 0)
    })?;
    let range = send
        .receiver()
        .filter(|begin| begin.is(Kind::Begin) && begin.child_count() == 1)?
        .node(0)
        .filter(|range| range.kind().is_range())?;
    let limit = |index| {
        range
            .node(index)
            .filter(|n| n.is(Kind::Int))?
            .child(0)
            .int()
    };
    let (min, max) = (limit(0)?, limit(1)?);
    Some((send, max - min + i128::from(range.is(Kind::Irange))))
}

impl<'a> Cop<'a> for EachForSimpleLoop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some((send, count)) = each_range(node) {
            cx.add(send, MSG, |fix| {
                fix.replace(send, format!("{count}.times"));
            });
        }
    }
}
