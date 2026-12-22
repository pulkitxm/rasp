use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &[
        "to_s", "to_sym", "to_i", "to_f", "to_r", "to_c", "to_a", "to_h", "to_set", "to_d",
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantTypeConversion),
    ..CopDef::new("Lint/RedundantTypeConversion")
};

struct RedundantTypeConversion;

fn is_literal_of(node: Node<'_>, conversion: &str) -> bool {
    match conversion {
        "to_s" => node.is_any(&[Kind::Str, Kind::Dstr]),
        "to_sym" => node.is_any(&[Kind::Sym, Kind::Dsym]),
        "to_i" => node.is(Kind::Int),
        "to_f" => node.is(Kind::Float),
        "to_r" => node.is(Kind::Rational),
        "to_c" => node.is(Kind::Complex),
        "to_a" => node.is(Kind::Array),
        "to_h" => node.is(Kind::Hash),
        _ => false,
    }
}

fn is_kernel_constructor(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Send)
        && node.is_method(name)
        && node
            .receiver()
            .is_none_or(|receiver| receiver.is_global_const("Kernel"))
}

fn is_class_constructor(node: Node<'_>, class: &str, methods: &[&str]) -> bool {
    node.is(Kind::Send)
        && node.is_method_in(methods)
        && node.receiver().is_some_and(|r| r.is_global_const(class))
}

fn is_hash_block(node: Node<'_>) -> bool {
    node.is(Kind::Block)
        && node.send_node().is_some_and(|send| {
            send.child_count() == 2 && is_class_constructor(send, "Hash", &["new"])
        })
}

fn is_constructor_of(node: Node<'_>, conversion: &str) -> bool {
    match conversion {
        "to_s" => {
            is_class_constructor(node, "String", &["new"]) || is_kernel_constructor(node, "String")
        }
        "to_i" => is_kernel_constructor(node, "Integer"),
        "to_f" => is_kernel_constructor(node, "Float"),
        "to_d" => is_kernel_constructor(node, "BigDecimal"),
        "to_r" => is_kernel_constructor(node, "Rational"),
        "to_c" => is_kernel_constructor(node, "Complex"),
        "to_a" => {
            is_class_constructor(node, "Array", &["new", "[]"])
                || is_kernel_constructor(node, "Array")
        }
        "to_h" => {
            is_hash_block(node)
                || is_class_constructor(node, "Hash", &["new", "[]"])
                || is_kernel_constructor(node, "Hash")
        }
        "to_set" => is_class_constructor(node, "Set", &["new", "[]"]),
        _ => false,
    }
}

fn is_exception_disabled(argument: &Node<'_>) -> bool {
    argument.is(Kind::Hash)
        && argument.child_count() == 1
        && argument.node(0).is_some_and(|pair| {
            pair.is(Kind::Pair)
                && pair
                    .key()
                    .is_some_and(|key| key.sym(0) == Some("exception"))
                && pair.value().is_some_and(|value| value.is(Kind::False))
        })
}

fn is_redundant(receiver: Node<'_>, conversion: &str) -> bool {
    is_literal_of(receiver, conversion)
        || (is_constructor_of(receiver, conversion)
            && !receiver.arguments().iter().any(is_exception_disabled))
        || (receiver.is_call()
            && (receiver.is_method(conversion)
                || (conversion == "to_s" && receiver.is_method_in(&["inspect", "to_json"]))))
}

impl<'a> Cop<'a> for RedundantTypeConversion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let method = node.method_name();
        if node.has_arguments()
            || (matches!(method, "to_h" | "to_set")
                && node.parent().is_some_and(Node::is_any_block))
        {
            return;
        }
        let Some(mut receiver) = node.receiver() else {
            return;
        };
        while receiver.is(Kind::Begin)
            && receiver.child_count() == 1
            && let Some(inner) = receiver.node(0)
        {
            receiver = inner;
        }
        let (Some(dot), Some(selector)) = (node.loc_dot(), node.loc_selector()) else {
            return;
        };
        if is_redundant(receiver, method) {
            cx.add(selector, format!("Redundant `{method}` detected."), |fix| {
                fix.remove(dot.join(node.loc_end().unwrap_or(selector)));
            });
        }
    }
}
