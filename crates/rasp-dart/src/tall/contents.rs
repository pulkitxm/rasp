use crate::ast::{Ast, Node, NodeId};
use crate::token::TokenKind;

#[derive(Clone, Copy, Debug, Default)]
struct Contents {
    is_named_collection: bool,
    collections: usize,
    named_arguments: usize,
    nested_named_arguments: usize,
}

impl Contents {
    fn total_named_arguments(self) -> usize {
        self.named_arguments + self.nested_named_arguments
    }
}

#[derive(Debug, Default)]
pub(super) struct ExpressionContents {
    outermost: Contents,
    stack: Vec<Contents>,
}

fn is_trivial(ast: &Ast, expression: NodeId) -> bool {
    match ast.node(expression) {
        Node::NullLiteral(_)
        | Node::BooleanLiteral(_)
        | Node::IntegerLiteral(_)
        | Node::DoubleLiteral(_) => true,
        Node::PrefixExpression(prefix) => {
            ast.kind(prefix.operator) == TokenKind::Minus && is_trivial(ast, prefix.operand)
        }
        _ => false,
    }
}

impl ExpressionContents {
    fn innermost(&mut self) -> &mut Contents {
        self.stack.last_mut().unwrap_or(&mut self.outermost)
    }

    pub fn begin_call(&mut self, ast: &Ast, arguments: &[NodeId]) {
        let named_arguments = arguments
            .iter()
            .filter(|&&argument| match ast.node(argument) {
                Node::NamedArgument(argument) => !is_trivial(ast, argument.argument_expression),
                _ => false,
            })
            .count();
        self.stack.push(Contents {
            named_arguments,
            ..Contents::default()
        });
    }

    pub fn end_call(&mut self) -> bool {
        let contents = self.end();
        contents.total_named_arguments() > 2
            && contents.named_arguments > 0
            && contents.nested_named_arguments > 0
    }

    pub fn begin_collection(&mut self, is_named: bool) {
        self.innermost().collections += 1;
        self.stack.push(Contents {
            is_named_collection: is_named,
            ..Contents::default()
        });
    }

    pub fn end_collection(&mut self, elements: usize) -> bool {
        let contents = self.end();
        contents.collections > 0
            || elements > 1 && contents.is_named_collection && contents.total_named_arguments() > 0
    }

    fn end(&mut self) -> Contents {
        let contents = self.stack.pop().unwrap_or_default();
        let parent = self.innermost();
        parent.collections += contents.collections;
        parent.nested_named_arguments += contents.total_named_arguments();
        contents
    }
}
