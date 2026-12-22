use crate::ast::{
    DeclaredIdentifier, IfElement, IfStatement, Node, NodeId, NodeList, SwitchExpression,
    SwitchExpressionCase, SwitchStatement,
};
use crate::token::TokenId;

use super::factory::{Condition, Parameter};
use super::list_builder::ListBuilder;
use super::piece::{CaseExpression, Commas, Kind, ListStyle, PieceId, Section};
use super::sequence_builder::SequenceBuilder;
use super::state::{Indent, SPLIT};
use super::writer::{Context, Visitor};

#[derive(Clone, Copy)]
pub(super) struct Loop {
    pub await_keyword: Option<TokenId>,
    pub keyword: TokenId,
    pub left_parenthesis: TokenId,
    pub parts: NodeId,
    pub right_parenthesis: TokenId,
    pub body: NodeId,
    pub has_block_body: bool,
    pub force_split_body: bool,
}

#[derive(Clone, Copy)]
struct ClassicParts {
    initializer: Option<NodeId>,
    left_separator: TokenId,
    condition: Option<NodeId>,
    right_separator: TokenId,
    updaters: NodeList,
}

struct Case {
    labels: NodeList,
    keyword: TokenId,
    value: CaseValue,
    colon: TokenId,
    statements: NodeList,
}

enum CaseValue {
    Expression(NodeId),
    Pattern(NodeId),
    Default,
}

impl Visitor<'_> {
    pub fn write_for(&mut self, node: &Loop) {
        let keyword = self.build(|v| {
            v.modifier(node.await_keyword);
            v.token(node.keyword);
        });
        let parts = match *self.ast.node(node.parts) {
            Node::ForPartsWithDeclarations(parts) => self.classic_parts(
                node,
                &ClassicParts {
                    initializer: Some(parts.variables),
                    left_separator: parts.left_separator,
                    condition: parts.condition,
                    right_separator: parts.right_separator,
                    updaters: parts.updaters,
                },
            ),
            Node::ForPartsWithExpression(parts) => self.classic_parts(
                node,
                &ClassicParts {
                    initializer: parts.initialization,
                    left_separator: parts.left_separator,
                    condition: parts.condition,
                    right_separator: parts.right_separator,
                    updaters: parts.updaters,
                },
            ),
            Node::ForPartsWithPattern(parts) => self.classic_parts(
                node,
                &ClassicParts {
                    initializer: Some(parts.variables),
                    left_separator: parts.left_separator,
                    condition: parts.condition,
                    right_separator: parts.right_separator,
                    updaters: parts.updaters,
                },
            ),
            Node::ForEachPartsWithDeclaration(parts) => self.build(|v| {
                v.token(node.left_parenthesis);
                if let Node::DeclaredIdentifier(variable) = *v.ast.node(parts.loop_variable) {
                    let first = v.ast.begin(parts.loop_variable);
                    v.write_declared_for_in(first, &variable, parts.in_keyword, parts.iterable);
                } else {
                    v.fail("unexpected loop variable");
                }
                v.token(node.right_parenthesis);
            }),
            Node::ForEachPartsWithIdentifier(parts) => self.build(|v| {
                v.token(node.left_parenthesis);
                v.write_for_in(parts.identifier, parts.in_keyword, parts.iterable);
                v.token(node.right_parenthesis);
            }),
            Node::ForEachPartsWithPattern(parts) => self.build(|v| {
                v.token(node.left_parenthesis);
                let first = v
                    .list(parts.metadata)
                    .first()
                    .map_or(parts.keyword, |&annotation| v.ast.begin(annotation));
                v.hoist_leading_comments(first, |v| {
                    v.build_with_metadata(parts.metadata, true, |v| {
                        v.token(parts.keyword);
                        v.space();
                        v.write_for_in(parts.pattern, parts.in_keyword, parts.iterable);
                    })
                });
                v.token(node.right_parenthesis);
            }),
            _ => {
                self.fail("unexpected loop parts");
                return;
            }
        };
        let body = self.node_piece(node.body);
        let indent = match self.ast.node(node.parts) {
            Node::ForEachPartsWithDeclaration(parts) => {
                !self.ast.metadata(parts.loop_variable).is_empty()
            }
            Node::ForEachPartsWithPattern(parts) => !parts.metadata.is_empty(),
            _ => false,
        };
        let header = self.pieces.add(Kind::For {
            keyword,
            parts,
            indent,
        });
        if node.has_block_body {
            self.add(header);
            self.space();
            self.add(body);
            return;
        }
        let piece = self.pieces.add(Kind::ControlFlow {
            sections: vec![Section {
                header,
                statement: body,
                is_block: false,
            }],
            is_statement: true,
        });
        if node.force_split_body {
            self.pieces.pin(piece, SPLIT);
        }
        self.add(piece);
    }

    fn classic_parts(&mut self, node: &Loop, parts: &ClassicParts) -> PieceId {
        let has_comments = [
            parts.left_separator,
            parts.right_separator,
            node.right_parenthesis,
        ]
        .iter()
        .any(|&token| self.ast.has_comments_before(token));
        if parts.initializer.is_none()
            && parts.condition.is_none()
            && parts.updaters.is_empty()
            && !has_comments
        {
            return self.build(|v| {
                v.token(node.left_parenthesis);
                v.token(parts.left_separator);
                v.token(parts.right_separator);
                v.token(node.right_parenthesis);
            });
        }
        let mut list = ListBuilder::new(ListStyle::commas(Commas::None));
        list.left_bracket(self, node.left_parenthesis);
        for (clause, separator, context) in [
            (
                parts.initializer,
                parts.left_separator,
                Context::ForLoopVariable,
            ),
            (parts.condition, parts.right_separator, Context::None),
        ] {
            let first = clause.map_or(separator, |clause| self.ast.begin(clause));
            list.add_comments_before(self, first);
            let piece = match clause {
                Some(clause) => self.build(|v| {
                    v.visit_in(clause, context);
                    v.token(separator);
                }),
                None => self.token_piece(separator),
            };
            list.add(piece);
        }
        let updaters = self.list(parts.updaters);
        if let Some(&first) = updaters.first() {
            list.add_comments_before(self, self.ast.begin(first));
            let preserves_comma = self
                .style
                .preserves_comma_before(self.ast, node.right_parenthesis);
            let mut inner = ListBuilder::new(ListStyle::commas(if preserves_comma {
                Commas::Trailing
            } else {
                Commas::NonTrailing
            }));
            inner.visit_all(self, updaters);
            list.add_inner_builder(self, inner, preserves_comma);
        }
        list.right_bracket(self, node.right_parenthesis);
        list.build(self, false, true)
    }

    fn write_for_in(&mut self, left: NodeId, in_keyword: TokenId, iterable: NodeId) {
        self.hoist_leading_comments(self.ast.begin(left), |v| {
            let variable = v.node_piece_in(left, Context::ForLoopVariable);
            v.for_in_piece(variable, in_keyword, iterable)
        });
    }

    fn write_declared_for_in(
        &mut self,
        first: TokenId,
        variable: &DeclaredIdentifier,
        in_keyword: TokenId,
        iterable: NodeId,
    ) {
        self.hoist_leading_comments(first, |v| {
            v.build_with_metadata(variable.metadata, true, |v| {
                let left = v.build(|v| {
                    v.write_parameter(&Parameter {
                        modifiers: [variable.keyword, None, None],
                        ty: variable.ty,
                        name: Some(variable.name),
                        ..Parameter::default()
                    });
                });
                let piece = v.for_in_piece(left, in_keyword, iterable);
                v.add(piece);
            })
        });
    }

    fn for_in_piece(
        &mut self,
        variable: PieceId,
        in_keyword: TokenId,
        iterable: NodeId,
    ) -> PieceId {
        let sequence = self.build(|v| {
            v.token(in_keyword);
            v.space();
            v.visit(iterable);
        });
        self.pieces.add(Kind::ForIn {
            variable,
            sequence,
            can_block_split_sequence: self.ast.can_block_split(iterable),
            is_3_7: self.style.is_3_7,
        })
    }

    fn add_section(&mut self, piece: PieceId, section: Section) {
        if let Kind::ControlFlow { sections, .. } = self.pieces.kind_mut(piece) {
            sections.push(section);
        }
    }

    fn element_section(&mut self, header: PieceId, element: NodeId) -> Section {
        let spread = self.ast.spread_collection(element);
        let statement = self.node_piece(spread.map_or(element, |(_, expression)| expression));
        Section {
            header,
            statement,
            is_block: spread.is_some(),
        }
    }

    fn write_spread_operator(&mut self, element: NodeId) {
        if let Some((operator, _)) = self.ast.spread_collection(element) {
            self.space();
            self.token(operator);
        }
    }

    pub fn write_if_element(&mut self, node: &IfElement) {
        let piece = self.pieces.add(Kind::ControlFlow {
            sections: Vec::new(),
            is_statement: false,
        });
        let mut preceding_else = None;
        let mut element = *node;
        loop {
            let header = self.build(|v| {
                v.modifier(preceding_else);
                v.write_if_condition(&Condition {
                    keyword: element.if_keyword,
                    left_parenthesis: element.left_parenthesis,
                    expression: element.expression,
                    case_clause: element.case_clause,
                    right_parenthesis: element.right_parenthesis,
                });
                v.write_spread_operator(element.then_element);
            });
            let section = self.element_section(header, element.then_element);
            if self.ast.is_control_flow_element(element.then_element) {
                self.pieces.pin(piece, SPLIT);
            }
            self.add_section(piece, section);
            let Some(else_element) = element.else_element else {
                break;
            };
            if let Node::IfElement(next) = *self.ast.node(else_element) {
                preceding_else = element.else_keyword;
                element = next;
                continue;
            }
            let header = self.build(|v| {
                v.token(element.else_keyword);
                v.write_spread_operator(else_element);
            });
            let section = self.element_section(header, else_element);
            self.add_section(piece, section);
            break;
        }
        self.add(piece);
    }

    fn is_block(&self, node: NodeId) -> bool {
        matches!(self.ast.node(node), Node::Block(_))
    }

    pub fn write_if_statement(&mut self, node: &IfStatement) {
        let mut sections = Vec::new();
        let mut preceding_else = None;
        let mut statement = *node;
        loop {
            let header = self.build(|v| {
                v.modifier(preceding_else);
                v.write_if_condition(&Condition {
                    keyword: statement.if_keyword,
                    left_parenthesis: statement.left_parenthesis,
                    expression: statement.expression,
                    case_clause: statement.case_clause,
                    right_parenthesis: statement.right_parenthesis,
                });
                v.space();
            });
            let then_statement = statement.then_statement;
            let is_block = self.is_block(then_statement);
            let piece = if is_block && statement.else_statement.is_some() {
                self.build(|v| v.write_block(then_statement, true))
            } else {
                self.node_piece(then_statement)
            };
            sections.push(Section {
                header,
                statement: piece,
                is_block,
            });
            let Some(else_statement) = statement.else_statement else {
                break;
            };
            if let Node::IfStatement(next) = *self.ast.node(else_statement) {
                preceding_else = statement.else_keyword;
                statement = next;
                continue;
            }
            let header = self.build(|v| v.modifier(statement.else_keyword));
            let piece = self.node_piece(else_statement);
            sections.push(Section {
                header,
                statement: piece,
                is_block: self.is_block(else_statement),
            });
            break;
        }
        let piece = self.pieces.add(Kind::ControlFlow {
            sections,
            is_statement: true,
        });
        if self.is_block(node.then_statement) || node.else_statement.is_some() {
            self.pieces.pin(piece, SPLIT);
        }
        self.add(piece);
    }

    pub fn write_while(&mut self, condition: &Condition, body: NodeId) {
        let header = self.build(|v| {
            v.write_control_flow_start(condition);
            v.space();
        });
        let statement = self.node_piece(body);
        let is_block = self.is_block(body);
        self.add_piece(Kind::ControlFlow {
            sections: vec![Section {
                header,
                statement,
                is_block,
            }],
            is_statement: true,
        });
    }

    pub fn write_switch_expression(&mut self, node: &SwitchExpression) {
        let mut list = ListBuilder::new(ListStyle::SPACED);
        let bracket = self.build(|v| {
            v.write_control_flow_start(&Condition {
                keyword: node.switch_keyword,
                left_parenthesis: node.left_parenthesis,
                expression: node.expression,
                case_clause: None,
                right_parenthesis: node.right_parenthesis,
            });
            v.space();
            v.token(node.left_bracket);
        });
        list.add_left_bracket(bracket);
        list.visit_all(self, self.list(node.cases));
        list.right_bracket(self, node.right_bracket);
        let piece = list.build(self, !node.cases.is_empty(), true);
        self.add(piece);
    }

    pub fn write_switch_expression_case(&mut self, node: &SwitchExpressionCase) {
        let (pattern, when_clause) = self.guarded_pattern(node.guarded_pattern);
        let pattern_piece = self.node_piece_in(pattern, Context::SwitchExpressionCase);
        let guard = when_clause.map(|clause| self.node_piece(clause));
        let arrow = self.token_piece(node.arrow);
        let body = self.node_piece(node.expression);
        self.add_piece(Kind::CaseExpression(Box::new(CaseExpression {
            pattern: pattern_piece,
            guard,
            arrow,
            body,
            can_block_split_pattern: self.ast.can_block_split(pattern),
            pattern_is_logical_or: matches!(self.ast.node(pattern), Node::LogicalOrPattern(_)),
            can_block_split_body: !self.style.is_3_7 || self.ast.can_block_split(node.expression),
        })));
    }

    fn switch_member(&self, node: NodeId) -> Option<Case> {
        Some(match self.ast.node(node) {
            Node::SwitchCase(node) => Case {
                labels: node.labels,
                keyword: node.keyword,
                value: CaseValue::Expression(node.expression),
                colon: node.colon,
                statements: node.statements,
            },
            Node::SwitchPatternCase(node) => Case {
                labels: node.labels,
                keyword: node.keyword,
                value: CaseValue::Pattern(node.guarded_pattern),
                colon: node.colon,
                statements: node.statements,
            },
            Node::SwitchDefault(node) => Case {
                labels: node.labels,
                keyword: node.keyword,
                value: CaseValue::Default,
                colon: node.colon,
                statements: node.statements,
            },
            _ => return None,
        })
    }

    pub fn write_switch_statement(&mut self, node: &SwitchStatement) {
        self.write_control_flow_start(&Condition {
            keyword: node.switch_keyword,
            left_parenthesis: node.left_parenthesis,
            expression: node.expression,
            case_clause: None,
            right_parenthesis: node.right_parenthesis,
        });
        self.space();
        let mut sequence = SequenceBuilder::default();
        sequence.left_bracket(self, node.left_bracket);
        for &member in self.list(node.members) {
            let Some(member) = self.switch_member(member) else {
                self.fail("unexpected switch member");
                return;
            };
            for &label in self.list(member.labels) {
                sequence.visit(self, label);
            }
            sequence.add_comments_before(self, member.keyword);
            let case = self.build(|v| {
                v.token(member.keyword);
                match member.value {
                    CaseValue::Expression(expression) => v.visit_after_space(Some(expression)),
                    CaseValue::Pattern(guarded) => {
                        v.space();
                        v.write_case_pattern(guarded);
                    }
                    CaseValue::Default => {}
                }
                v.token(member.colon);
            });
            sequence.add_without_blank_after(case);
            for &statement in self.list(member.statements) {
                sequence.visit_indented(self, statement);
            }
        }
        sequence.right_bracket(self, node.right_bracket);
        let piece = sequence.build(self, false);
        self.add(piece);
    }

    fn write_case_pattern(&mut self, guarded: NodeId) {
        let (pattern, when_clause) = self.guarded_pattern(guarded);
        let mut piece = self.node_piece(pattern);
        if let Some(when_clause) = when_clause {
            let guard = self.node_piece(when_clause);
            piece = self.infix_piece(&[piece, guard], Indent::Expression);
        }
        self.add(piece);
    }
}
