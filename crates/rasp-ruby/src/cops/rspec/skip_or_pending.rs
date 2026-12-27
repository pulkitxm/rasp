use crate::ast::Node;
use crate::kind::Kind;

const NAMES: &[&str] = &["skip", "pending"];

fn is_name(node: Node<'_>) -> bool {
    node.is(Kind::Sym) && node.sym(0).is_some_and(|name| NAMES.contains(&name))
}

fn is_reason(pair: Node<'_>) -> bool {
    pair.is(Kind::Pair)
        && pair.key().is_some_and(is_name)
        && pair
            .value()
            .is_some_and(|value| value.is_any(&[Kind::True, Kind::Str, Kind::Dstr]))
}

#[must_use]
pub fn is_skipped_in_metadata(call: Node<'_>) -> bool {
    let arguments = call.arguments();
    call.is(Kind::Send)
        && (arguments.iter().copied().any(is_name)
            || arguments
                .last()
                .is_some_and(|last| last.is(Kind::Hash) && last.child_nodes().any(is_reason)))
}

#[must_use]
pub fn is_skipped_inside(block: Node<'_>) -> bool {
    block.is(Kind::Block)
        && block.child_nodes().any(|child| {
            child.is(Kind::Send) && child.receiver().is_none() && child.is_method_in(NAMES)
        })
}
