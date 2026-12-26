use crate::ast::Node;
use crate::kind::Kind;

crate::patterns! {
    ENUMERATION = r"(class (const ...) (const (const nil? :T) :Enum) ...)";
}

pub(super) fn is_enumeration(class: Node<'_>) -> bool {
    ENUMERATION.matches(class)
}

pub(super) fn surrounding_enumeration(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestor_of(&[Kind::Class])
        .filter(|class| is_enumeration(*class))
}
