use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::is_frozen_string_literal;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["freeze"],
    autocorrect: true,
    make: |_| Box::new(RedundantFreeze),
    ..CopDef::new("Style/RedundantFreeze")
};

struct RedundantFreeze;

const COUNT_METHODS: &[&str] = &["count", "length", "size"];

fn is_immutable_literal<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let node = node
        .node(0)
        .filter(|_| node.is(Kind::Begin))
        .unwrap_or(node);
    node.kind().is_immutable_literal()
        || is_frozen_string_literal(cx, node)
        || (cx.ruby >= 30 && (node.is(Kind::Regexp) || node.kind().is_range()))
}

fn is_number(node: Option<Node<'_>>) -> bool {
    node.is_some_and(|n| n.is_any(&[Kind::Float, Kind::Int]))
}

fn only_child(node: Node<'_>) -> Option<Node<'_>> {
    node.node(0)
        .filter(|_| node.is(Kind::Begin) && node.child_count() == 1)
}

fn is_numeric_operation(node: Node<'_>) -> bool {
    is_number(Some(node))
        || only_child(node).is_some_and(is_numeric_operation)
        || (is_operation(node)
            && node.is_arithmetic_operation()
            && node.receiver().is_some_and(is_numeric_operation)
            && node.first_argument().is_some_and(is_numeric_operation))
}

fn is_operation(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 3
}

fn is_operation_immutable(node: Node<'_>) -> bool {
    is_operation(node)
        && (node.is_comparison_method()
            || (is_number(node.receiver())
                && (node.is_arithmetic_operation() || node.is_method("<<")))
            || (node.is_arithmetic_operation()
                && is_number(node.first_argument())
                && node.receiver().is_some_and(is_numeric_operation)))
}

fn is_count(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method_in(COUNT_METHODS)
}

impl<'a> Cop<'a> for RedundantFreeze {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver() else {
            return;
        };
        if !is_immutable_literal(cx, receiver)
            && !only_child(receiver).is_some_and(is_operation_immutable)
            && !is_count(receiver.send_node().unwrap_or(receiver))
        {
            return;
        }
        let message = "Do not freeze immutable objects, as freezing them has no effect.";
        cx.add(node, message, |fix| {
            match (node.loc_dot(), node.loc_selector()) {
                (Some(dot), Some(selector)) => fix.remove(dot.join(selector)),
                _ => cx.abort(),
            }
        });
    }
}
