use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[must_use]
pub fn is_safe_assignment_allowed(cx: &Cx<'_>) -> bool {
    cx.config.truthy("AllowSafeAssignment")
}

#[must_use]
pub fn is_empty_condition(node: Node<'_>) -> bool {
    node.is(Kind::Begin) && node.child_count() == 0
}

#[must_use]
pub fn is_safe_assignment(node: Node<'_>) -> bool {
    node.is(Kind::Begin)
        && node.child_count() == 1
        && node.node(0).is_some_and(|inner| {
            inner.kind().is_equals_asgn() || (inner.is_call() && inner.is_setter_method())
        })
}
