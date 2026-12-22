use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["rand"],
    make: |_| Box::new(RandOne),
    ..CopDef::new("Lint/RandOne")
};

struct RandOne;

fn is_one(node: Node<'_>) -> bool {
    match (node.kind(), node.child(0)) {
        (Kind::Int, child) => child.int().is_some_and(|number| number.abs() == 1),
        (Kind::Float, child) => child
            .float()
            .is_some_and(|number| (number.abs() - 1.0).abs() == 0.0),
        _ => false,
    }
}

impl<'a> Cop<'a> for RandOne {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.child_count() == 3
            && node
                .receiver()
                .is_none_or(|receiver| receiver.is_global_const("Kernel"))
            && node.node(2).is_some_and(is_one)
        {
            cx.offense(
                node,
                format!(
                    "`{}` always returns `0`. Perhaps you meant `rand(2)` or `rand`?",
                    node.source()
                ),
            );
        }
    }
}
