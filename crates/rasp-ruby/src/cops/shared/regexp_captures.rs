use crate::ast::Node;
use crate::regexp::{Captures, captures};

#[must_use]
pub fn regexp_captures(regexp: Node<'_>) -> Captures {
    let count = regexp.child_count().saturating_sub(1);
    let source: String = regexp.child_nodes().take(count).map(Node::source).collect();
    captures(&source, regexp.has_regexp_option("x"))
}
