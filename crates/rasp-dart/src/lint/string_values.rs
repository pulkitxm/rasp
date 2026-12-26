use super::Linter;
use super::scope::Declaration;
use super::types::MOST_ALIASES;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const STRING: &str = "String";

impl Linter<'_> {
    pub(super) fn is_string(&self, node: NodeId, steps: usize) -> Option<bool> {
        let ast = self.ast;
        let steps = steps.checked_sub(1)?;
        match ast.node(node) {
            Node::SimpleStringLiteral(_)
            | Node::StringInterpolation(_)
            | Node::AdjacentStrings(_) => Some(true),
            Node::ParenthesizedExpression(inner) => self.is_string(inner.expression, steps),
            Node::ConditionalExpression(conditional) => {
                let then = self.is_string(conditional.then_expression, steps)?;
                (then == self.is_string(conditional.else_expression, steps)?).then_some(then)
            }
            Node::BinaryExpression(binary)
                if matches!(ast.kind(binary.operator), TokenKind::Plus | TokenKind::Star) =>
            {
                self.is_string(binary.left_operand, steps).filter(|&is| is)
            }
            Node::AsExpression(cast) => match ast.node(cast.ty) {
                Node::NamedType(ty) => {
                    let is_plain = ty.import_prefix.is_none() && ty.question.is_none();
                    (is_plain && self.is_string_name(ty.name, node)).then_some(true)
                }
                _ => None,
            },
            Node::MethodInvocation(call) => {
                let has_target = call.target.is_some_and(|target| {
                    !matches!(ast.node(target), Node::SimpleIdentifier(_))
                        || self.resolve(target, ast.text(target)) != Some(Declaration::Prefix)
                });
                let is_plain = call
                    .operator
                    .is_some_and(|operator| ast.kind(operator) == TokenKind::Period);
                (has_target && is_plain && self.is_to_string(node, false)).then_some(true)
            }
            Node::SimpleIdentifier(_) => {
                let name = self.declared_name(node)?;
                self.is_string_variable(name, node).then_some(true)
            }
            _ => None,
        }
    }

    pub(super) fn is_core_value(&self, node: NodeId) -> bool {
        matches!(self.ast.node(node), Node::SimpleIdentifier(_))
            && self.declared_name(node).is_some_and(|name| {
                self.has_type(name, node, &["String", "bool", "double", "int", "num"])
            })
            || self.is_string(node, MOST_ALIASES) == Some(true)
    }

    fn declared_name(&self, node: NodeId) -> Option<TokenId> {
        match self.resolve(node, self.ast.text(node))? {
            Declaration::Local(name)
            | Declaration::Parameter(name)
            | Declaration::Member(_, name)
            | Declaration::TopLevel(_, name) => Some(name),
            _ => None,
        }
    }

    fn is_string_name(&self, name: TokenId, from: NodeId) -> bool {
        self.ast.lexeme(name) == STRING && self.resolve(from, STRING).is_none()
    }

    fn has_type(&self, name: TokenId, from: NodeId, types: &[&str]) -> bool {
        let ast = self.ast;
        let mut ty = ast.previous(name);
        if ast.kind(ty) == TokenKind::KwGet {
            ty = ast.previous(ty);
        }
        !matches!(
            ast.kind(ast.next(name)),
            TokenKind::OpenParen | TokenKind::Lt
        ) && ast.kind(ast.previous(ty)) != TokenKind::Period
            && types.contains(&ast.lexeme(ty))
            && self.resolve(from, ast.lexeme(ty)).is_none()
    }

    fn is_string_variable(&self, name: TokenId, from: NodeId) -> bool {
        if self.has_type(name, from, &[STRING]) {
            return true;
        }
        let ast = self.ast;
        let ty = ast.previous(name);
        let next = ast.next(name);
        let value = ast.next(next);
        matches!(
            ast.kind(ty),
            TokenKind::KwConst | TokenKind::KwFinal | TokenKind::KwVar
        ) && ast.kind(next) == TokenKind::Eq
            && ast.kind(value) == TokenKind::String
            && matches!(
                ast.kind(ast.next(value)),
                TokenKind::Semicolon | TokenKind::Comma
            )
    }
}
