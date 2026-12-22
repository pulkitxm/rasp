use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    make: |_| Box::new(NextWithoutAccumulator),
    ..CopDef::new("Lint/NextWithoutAccumulator")
};

struct NextWithoutAccumulator;

const MSG: &str = "Use `next` with an accumulator argument in a `reduce`.";

fn is_reduce_with_initial_value(send: Node<'_>) -> bool {
    send.is_call()
        && send.child_count() == 3
        && send.is_method_in(&["reduce", "inject"])
        && send.node(2).is_some_and(|initial| !initial.is(Kind::Sym))
}

impl<'a> Cop<'a> for NextWithoutAccumulator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body().filter(|body| body.is(Kind::Begin)) else {
            return;
        };
        if !node.send_node().is_some_and(is_reduce_with_initial_value) {
            return;
        }
        let void_next = body.each_node().find(|inner| {
            inner.is(Kind::Next)
                && inner.child_count() == 0
                && inner
                    .ancestors()
                    .find(|ancestor| ancestor.is_any_block())
                    .is_some_and(|block| block.same(node))
        });
        if let Some(void_next) = void_next {
            cx.offense(void_next, MSG);
        }
    }
}
