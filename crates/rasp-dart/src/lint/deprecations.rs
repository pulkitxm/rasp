use super::Linter;
use super::references::is_private;
use crate::ast::{Node, NodeId};
use crate::token::TokenId;

pub(super) const RULE: &str = "deprecated_consistency";

impl Linter<'_> {
    pub(super) fn deprecated_constructor(&mut self, owner: NodeId, node: NodeId) {
        const MESSAGE: &str = "Constructors in a deprecated class should be deprecated.";
        if !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        let (class, marked) = match ast.node(node) {
            Node::ConstructorDeclaration(_) => (self.owner(owner), Some(node)),
            _ => (Some(owner), self.primary_body(node)),
        };
        let is_class_deprecated = class.is_some_and(|class| self.is_deprecated(class));
        if !is_class_deprecated || marked.is_some_and(|node| self.is_deprecated(node)) {
            return;
        }
        let (start, end) = self.constructor_name_range(node);
        self.report(RULE, start, end, MESSAGE);
    }

    pub(super) fn deprecated_field(&mut self, node: NodeId, name: TokenId) {
        let ast = self.ast;
        let text = ast.lexeme(name);
        let Some(constructor) = ast.parent(node).and_then(|list| ast.parent(list)) else {
            return;
        };
        if is_private(text) {
            return;
        }
        let Some(field) = self.field(constructor, name) else {
            return;
        };
        let is_parameter_deprecated = self.is_deprecated(node);
        let is_field_deprecated = ast
            .parent(field.list)
            .is_some_and(|declaration| self.is_deprecated(declaration));
        if is_field_deprecated && !is_parameter_deprecated {
            self.report_node(
                RULE,
                node,
                "Parameters that initialize a deprecated field should be deprecated.",
            );
        } else if is_parameter_deprecated && !is_field_deprecated {
            self.report_token(
                RULE,
                field.name,
                "Fields that are initialized by a deprecated parameter should be deprecated.",
            );
        }
    }
}
