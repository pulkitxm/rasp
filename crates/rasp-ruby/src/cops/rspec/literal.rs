use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::frozen_string_literal::is_frozen_string_literal;
use crate::kind::Kind;
use crate::util::{inspect, str_text};

fn is_method_name(node: Node<'_>) -> bool {
    node.is(Kind::Str) && str_text(node).starts_with(['.', '#'])
}

#[must_use]
pub fn is_method_description(node: Node<'_>) -> bool {
    is_method_name(node) || (node.is(Kind::Dstr) && node.node(0).is_some_and(is_method_name))
}

#[must_use]
pub fn is_recursive_literal_or_const(node: Node<'_>) -> bool {
    let kind = node.kind();
    if kind.is_composite_literal() || matches!(kind, Kind::Begin | Kind::Pair) {
        node.child_nodes().all(is_recursive_literal_or_const)
    } else {
        kind == Kind::Const || kind.is_literal()
    }
}

#[must_use]
pub fn is_immutable(cx: &Cx<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Begin if node.is_parenthesized() => {
            node.child_nodes().all(|child| is_immutable(cx, child))
        }
        Kind::Str => is_frozen_string_literal(cx, node),
        kind => kind.is_basic_literal(),
    }
}

#[must_use]
pub fn single_quoted(text: &str) -> String {
    if text.contains(['\'', '\\']) {
        inspect(text)
    } else {
        format!("'{text}'")
    }
}
