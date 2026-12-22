use crate::ast::Node;

#[must_use]
pub fn integer_part(node: Node<'_>) -> &str {
    let source = node.source();
    let digits = source.strip_prefix(['+', '-']).unwrap_or(source);
    digits.split(['e', 'E', '.']).next().unwrap_or_default()
}
