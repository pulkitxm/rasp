use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::OpAsgn, Kind::Send, Kind::Csend],
    methods: &["hash", "^", "+", "*", "|"],
    make: |_| Box::new(CompoundHash),
    ..CopDef::new("Security/CompoundHash")
};

struct CompoundHash;

fn is_combinator(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Send, Kind::OpAsgn])
        && node.child_count() == 3
        && matches!(node.sym(1), Some("^" | "+" | "*" | "|"))
}

fn is_hash_definition(node: Node<'_>) -> bool {
    let defines_hash = match node.kind() {
        Kind::Def | Kind::Defs => node.is_method("hash"),
        Kind::Block => node.send_node().is_some_and(|send| {
            send.is(Kind::Send)
                && send.is_method_in(&["define_method", "define_singleton_method"])
                && send.child_count() == 3
                && send
                    .node(2)
                    .is_some_and(|name| name.is(Kind::Sym) && name.sym(0) == Some("hash"))
        }),
        _ => false,
    };
    defines_hash
        && node
            .args_node()
            .is_some_and(|args| args.is(Kind::Args) && args.child_count() == 0)
}

fn is_array_hash(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.is_method("hash")
        && node.receiver().is_some_and(|r| r.is(Kind::Array))
}

fn message(node: Node<'_>) -> Option<&'static str> {
    if is_combinator(node)
        && !node.ancestors().any(is_combinator)
        && node.ancestors().any(is_hash_definition)
    {
        return Some("Use `[...].hash` instead of combining hash values manually.");
    }
    if is_array_hash(node) && node.receiver().is_some_and(|r| r.child_count() == 1) {
        return Some(
            "Delegate hash directly without wrapping in an array when only using a single value.",
        );
    }
    let is_element = node.child_count() == 2
        && node.sym(1) == Some("hash")
        && node
            .parent()
            .and_then(Node::parent)
            .is_some_and(is_array_hash);
    is_element.then_some("Calling .hash on elements of a hashed array is redundant.")
}

impl<'a> Cop<'a> for CompoundHash {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(message) = message(node) {
            cx.offense(node, message);
        }
    }
}
