use super::collections::Collection;
use super::visitor::Visitor;
use crate::ast::{CastPattern, Node, NodeId, PatternField};
use crate::token::TokenId;

impl<'a> Visitor<'a> {
    pub(super) fn visit_pattern(&mut self, _: NodeId, node: &'a Node) -> bool {
        match node {
            Node::AssignedVariablePattern(node) => self.token(node.name),
            Node::CastPattern(node) => self.visit_cast_pattern(node),
            Node::ConstantPattern(node) => {
                self.modifier(node.const_keyword);
                self.visit(node.expression);
            }
            Node::DeclaredVariablePattern(node) => {
                self.visit_variable_pattern(node.keyword, node.ty, node.name);
            }
            Node::WildcardPattern(node) => {
                self.visit_variable_pattern(node.keyword, node.ty, node.name);
            }
            Node::ListPattern(node) => self.visit_collection(&Collection {
                type_arguments: node.type_arguments,
                ..Collection::new(
                    node.left_bracket,
                    self.list(node.elements),
                    node.right_bracket,
                )
            }),
            Node::MapPattern(node) => self.visit_collection(&Collection {
                type_arguments: node.type_arguments,
                ..Collection::new(
                    node.left_bracket,
                    self.list(node.elements),
                    node.right_bracket,
                )
            }),
            Node::RecordPattern(node) => self.visit_collection(&Collection {
                is_record: true,
                ..Collection::new(
                    node.left_parenthesis,
                    self.list(node.fields),
                    node.right_parenthesis,
                )
            }),
            Node::ObjectPattern(node) => {
                self.visit(node.ty);
                self.visit_collection(&Collection::new(
                    node.left_parenthesis,
                    self.list(node.fields),
                    node.right_parenthesis,
                ));
            }
            Node::MapPatternEntry(node) => {
                self.visit_map_entry(node.key, node.separator, node.value);
            }
            Node::LogicalAndPattern(_) => {
                self.visit_infix(node, true, |visitor, operand| match visitor.node(operand) {
                    Node::LogicalAndPattern(and) => {
                        Some((and.left_operand, and.operator, and.right_operand))
                    }
                    _ => None,
                });
            }
            Node::LogicalOrPattern(_) => {
                self.visit_infix(node, true, |visitor, operand| match visitor.node(operand) {
                    Node::LogicalOrPattern(or) => {
                        Some((or.left_operand, or.operator, or.right_operand))
                    }
                    _ => None,
                });
            }
            Node::NullAssertPattern(node) => {
                self.visit(node.pattern);
                self.token(node.operator);
            }
            Node::NullCheckPattern(node) => {
                self.visit(node.pattern);
                self.token(node.operator);
            }
            Node::ParenthesizedPattern(node) => {
                self.visit_parenthesized(
                    node.left_parenthesis,
                    node.pattern,
                    node.right_parenthesis,
                );
            }
            Node::PatternField(node) => self.visit_pattern_field(node),
            Node::RelationalPattern(node) => {
                self.token(node.operator);
                self.space();
                self.visit(node.operand);
            }
            Node::RestPatternElement(node) => {
                self.token(node.operator);
                self.visit_opt(node.pattern);
            }
            _ => return false,
        }
        true
    }

    fn visit_cast_pattern(&mut self, node: &CastPattern) {
        self.builder.start_span();
        self.builder.nest_expression();
        self.visit(node.pattern);
        self.solo_split();
        self.token(node.as_token);
        self.space();
        self.visit(node.ty);
        self.builder.unnest();
        self.builder.end_span();
    }

    fn visit_variable_pattern(
        &mut self,
        keyword: Option<TokenId>,
        ty: Option<NodeId>,
        name: TokenId,
    ) {
        self.modifier(keyword);
        self.visit_before(ty, Self::solo_split);
        self.token(name);
    }

    fn visit_pattern_field(&mut self, node: &PatternField) {
        if let Some(name) = node.name
            && let Node::PatternFieldName(field) = self.node(name)
        {
            if let Some(name) = field.name {
                self.visit_named_node(name, field.colon, node.pattern, None);
                return;
            }
            self.token(field.colon);
        }
        self.visit(node.pattern);
    }

    pub(super) fn visit_if_condition(
        &mut self,
        (if_keyword, left): (TokenId, TokenId),
        condition: NodeId,
        case_clause: Option<NodeId>,
        right: TokenId,
    ) {
        self.builder.nest_expression();
        self.token(if_keyword);
        self.space();
        self.token(left);
        if let Some(clause) = case_clause
            && let Node::CaseClause(clause) = self.node(clause)
            && let Node::GuardedPattern(guarded) = self.node(clause.guarded_pattern)
        {
            self.builder.start_rule();
            self.visit(condition);
            _ = self.split();
            self.token(clause.case_keyword);
            self.space();
            self.builder.start_block_argument_nesting();
            self.builder.nest_expression_now(super::indent::EXPRESSION);
            self.visit(guarded.pattern);
            self.builder.unnest();
            self.builder.end_block_argument_nesting();
            self.builder.end_rule();
            if let Some(when_clause) = guarded.when_clause {
                self.builder.start_rule();
                _ = self.split();
                self.builder.start_block_argument_nesting();
                self.builder.nest_expression();
                self.visit_when_clause(when_clause);
                self.builder.unnest();
                self.builder.end_block_argument_nesting();
                self.builder.end_rule();
            }
        } else {
            self.visit(condition);
        }
        self.token(right);
        self.builder.unnest();
    }

    pub(super) fn visit_when_clause(&mut self, when_clause: NodeId) {
        if let Node::WhenClause(clause) = self.node(when_clause) {
            self.token(clause.when_keyword);
            self.space();
            self.visit(clause.expression);
        }
    }
}
