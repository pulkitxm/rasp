use super::Linter;
use crate::ast::{Node, NodeId};

impl Linter<'_> {
    pub(super) fn layout(&mut self, node: NodeId) {
        let ast = self.ast;
        self.trailing_comma(node);
        self.strings_in_list(node);
        match ast.node(node) {
            Node::SimpleStringLiteral(_) => {
                self.first_line_of_string(node);
                self.raw_string(node);
            }
            Node::StringInterpolation(_) => self.first_line_of_string(node),
            Node::AdjacentStrings(strings) => {
                self.adjacent_strings(node, ast.list(strings.strings));
            }
            Node::BinaryExpression(_) => self.string_concatenation(node),
            Node::ParenthesizedExpression(inner) => self.parenthesis(node, inner.expression),
            Node::IntegerLiteral(_) => self.rounded_integer(node),
            _ => {}
        }
    }
}
