use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Case],
    methods: &["==", "!=", "eql?", "equal?"],
    make: |_| Box::new(FloatComparison),
    ..CopDef::new("Lint/FloatComparison")
};

struct FloatComparison;

fn is_zero(node: Node<'_>) -> bool {
    let value = node.child(0);
    match node.kind() {
        Kind::Int => value.int() == Some(0),
        Kind::Float => value.float() == Some(0.0),
        Kind::Rational | Kind::Complex => !node.source().contains(|c: char| matches!(c, '1'..='9')),
        _ => false,
    }
}

fn is_safe_literal(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Begin => node.child(0).node().is_some_and(is_safe_literal),
        Kind::Nil => true,
        _ => is_zero(node),
    }
}

fn is_float(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Float => true,
        Kind::Send => is_float_send(node),
        Kind::Begin => node.child(0).node().is_some_and(is_float),
        _ => false,
    }
}

fn is_float_send(node: Node<'_>) -> bool {
    let receiver = node.receiver();
    let argument = node.first_argument();
    if node.is_arithmetic_operation() {
        return receiver.is_some_and(is_float) || argument.is_some_and(is_float);
    }
    if node.is_method_in(&["to_f", "Float", "fdiv"]) {
        return true;
    }
    let Some(receiver) = receiver.filter(|receiver| receiver.is(Kind::Float)) else {
        return false;
    };
    match node.method_name() {
        "@-" | "abs" | "magnitude" | "modulo" | "next_float" | "prev_float" | "quo" => true,
        "angle" | "arg" | "phase" => receiver.child(0).float().is_some_and(|value| value < 0.0),
        "ceil" | "floor" | "round" | "truncate" => argument
            .filter(|argument| argument.is(Kind::Int))
            .is_some_and(|argument| argument.child(0).int().is_some_and(|value| value > 0)),
        _ => false,
    }
}

impl<'a> Cop<'a> for FloatComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Case) {
            for condition in node.when_branches().into_iter().flat_map(Node::conditions) {
                if is_float(condition) && !is_safe_literal(condition) {
                    cx.offense(
                        condition,
                        "Avoid float literal comparisons in case statements as they are \
                         unreliable.",
                    );
                }
            }
            return;
        }
        let &[right] = node.arguments().as_slice() else {
            return;
        };
        let sides = || node.receiver().into_iter().chain([right]);
        if sides().any(is_safe_literal) || !sides().any(is_float) {
            return;
        }
        let kind = if node.is_method("!=") {
            "inequality"
        } else {
            "equality"
        };
        cx.offense(
            node,
            format!("Avoid {kind} comparisons of floats as they are unreliable."),
        );
    }
}
