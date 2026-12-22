use crate::ast::Node;
use crate::kind::Kind;

#[must_use]
pub fn is_do_end_block(node: Node<'_>) -> bool {
    node.is_any_block()
        && node.is_keywords()
        && !node.send_node().is_some_and(Node::is_lambda_literal)
}

#[must_use]
pub fn is_command_call(node: Node<'_>) -> bool {
    let node = node.send_node().unwrap_or(node);
    match node.kind() {
        Kind::Return => node.has_arguments(),
        Kind::Send | Kind::Csend | Kind::Super | Kind::Yield => {
            node.has_arguments()
                && !node.is_parenthesized()
                && !node.is_operator_method()
                && !node.is_setter_method()
        }
        _ => false,
    }
}
