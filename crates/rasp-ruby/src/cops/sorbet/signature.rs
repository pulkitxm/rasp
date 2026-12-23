use crate::ast::Node;
use crate::kind::Kind;

crate::patterns! {
    BARE = r"(block (send nil? :sig (sym :final)?) (args) ...)";
    WITH_RUNTIME = r"(block (send (const (const {nil? cbase} :T) :Sig) :sig (sym :final)?) (args) ...)";
    WITHOUT_RUNTIME = r"(block (send (const (const (const {nil? cbase} :T) :Sig) :WithoutRuntime) :sig (sym :final)?) (args) ...)";
}

pub(super) fn is_bare(node: Node<'_>) -> bool {
    BARE.matches(node)
}

pub(super) fn is_with_runtime(node: Node<'_>) -> bool {
    WITH_RUNTIME.matches(node)
}

pub(super) fn is_without_runtime(node: Node<'_>) -> bool {
    WITHOUT_RUNTIME.matches(node)
}

pub(super) fn is_signature(node: Node<'_>) -> bool {
    node.is(Kind::Block)
        && node.is_method("sig")
        && (is_bare(node) || is_with_runtime(node) || is_without_runtime(node))
}

pub(super) fn builders(signature: Node<'_>) -> Vec<Node<'_>> {
    let is_call = |node: &Node<'_>| node.is(Kind::Send);
    let mut calls = Vec::new();
    let mut next = signature.body().filter(is_call);
    while let Some(call) = next {
        calls.push(call);
        next = call.receiver().filter(is_call);
    }
    calls
}

pub(super) fn outermost_call(node: Node<'_>) -> Node<'_> {
    let mut outermost = node;
    while let Some(parent) = outermost.parent().filter(|parent| parent.is(Kind::Send)) {
        outermost = parent;
    }
    outermost
}
