use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[must_use]
pub fn is_dig(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    node.is_call()
        && node.is_method("dig")
        && !arguments.is_empty()
        && !arguments
            .iter()
            .any(|argument| argument.is_any(&[Kind::Hash, Kind::BlockPass]))
}

#[must_use]
pub fn is_dig_chain_enabled(cx: &Cx<'_>) -> bool {
    cx.all.cop_enabled("Style/DigChain")
}
