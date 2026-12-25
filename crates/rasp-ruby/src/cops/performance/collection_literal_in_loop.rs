use super::ENUMERABLE_METHODS;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    make: |_| Box::new(CollectionLiteralInLoop),
    ..CopDef::new("Performance/CollectionLiteralInLoop")
};

crate::patterns! {
    KERNEL_LOOP = r"(block (send {nil? (const nil? :Kernel)} :loop) ...)";
}

struct CollectionLiteralInLoop;

const LOOPS: &[Kind] = &[
    Kind::While,
    Kind::Until,
    Kind::For,
    Kind::WhilePost,
    Kind::UntilPost,
];
const ARRAY_METHODS: &[&str] = &[
    "&",
    "*",
    "+",
    "-",
    "<=>",
    "==",
    "[]",
    "assoc",
    "at",
    "bsearch",
    "bsearch_index",
    "combination",
    "deconstruct",
    "difference",
    "dig",
    "each_index",
    "empty?",
    "eql?",
    "fetch",
    "flatten",
    "hash",
    "index",
    "inspect",
    "intersection",
    "join",
    "last",
    "length",
    "pack",
    "permutation",
    "product",
    "rassoc",
    "repeated_combination",
    "repeated_permutation",
    "reverse",
    "rindex",
    "rotate",
    "sample",
    "shuffle",
    "size",
    "slice",
    "to_ary",
    "to_s",
    "transpose",
    "union",
    "values_at",
    "|",
];
const HASH_METHODS: &[&str] = &[
    "<",
    "<=",
    "==",
    ">",
    ">=",
    "[]",
    "assoc",
    "dig",
    "each_key",
    "each_pair",
    "each_value",
    "empty?",
    "eql?",
    "fetch",
    "fetch_values",
    "flatten",
    "has_key?",
    "has_value?",
    "hash",
    "inspect",
    "invert",
    "key",
    "key?",
    "keys?",
    "length",
    "merge",
    "rassoc",
    "rehash",
    "size",
    "slice",
    "to_hash",
    "to_proc",
    "to_s",
    "transform_keys",
    "transform_values",
    "value?",
    "values",
    "values_at",
];

fn is_optimized_include(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let [mut argument] = node.arguments()[..] else {
        return false;
    };
    if cx.ruby < 34 || !node.is_method("include?") {
        return false;
    }
    while argument.is(Kind::Send) {
        if argument.has_arguments() {
            return false;
        }
        match argument.receiver() {
            Some(receiver) => argument = receiver,
            None => break,
        }
    }
    argument.is_any(&[Kind::Str, Kind::Self_, Kind::Lvar, Kind::Ivar, Kind::Send])
}

fn is_enumerable_loop(ancestor: Node<'_>, literal: Node<'_>) -> bool {
    ancestor.is(Kind::Block)
        && ancestor.send_node().is_some_and(|send| {
            send.is(Kind::Send)
                && send.is_method_in(ENUMERABLE_METHODS)
                && send
                    .receiver()
                    .is_none_or(|receiver| receiver.each_node().all(|child| child != literal))
        })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let literal = node.receiver()?;
    let (class, methods) = match literal.kind() {
        Kind::Array => ("Array", ARRAY_METHODS),
        Kind::Hash => ("Hash", HASH_METHODS),
        _ => return None,
    };
    let size = i64::try_from(literal.child_count()).unwrap_or(i64::MAX);
    if !(node.is_method_in(methods) || node.is_method_in(ENUMERABLE_METHODS))
        || size < cx.config.int("MinSize").unwrap_or(1)
        || !literal.is_recursive_basic_literal()
        || (literal.is(Kind::Array) && is_optimized_include(cx, node))
    {
        return None;
    }
    let is_loop = |ancestor: Node<'a>| {
        ancestor.is_any(LOOPS)
            || KERNEL_LOOP.matches(ancestor)
            || is_enumerable_loop(ancestor, literal)
    };
    if literal.ancestors().any(is_loop) {
        cx.offense(
            literal,
            format!(
                "Avoid immutable {class} literals in loops. It is better to extract it into a local variable or a constant."
            ),
        );
    }
    Some(())
}

impl<'a> Cop<'a> for CollectionLiteralInLoop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
