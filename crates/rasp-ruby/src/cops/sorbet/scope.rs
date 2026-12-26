use crate::ast::Node;
use crate::kind::Kind;

pub(super) fn is_statically_scoped(node: Node<'_>) -> bool {
    let scope = match node.parent() {
        Some(parent) if parent.is(Kind::Begin) => parent.parent(),
        parent => parent,
    };
    scope.is_none_or(|scope| scope.is_any(&[Kind::Class, Kind::Module, Kind::Sclass]))
}
