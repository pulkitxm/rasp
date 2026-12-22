use crate::ast::{CascadeExpression, Node, NodeId};
use crate::token::TokenKind;

use super::piece::{Chain, Kind, PieceId};
use super::state::{Indent, SPLIT};
use super::writer::{Context, Visitor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallType {
    Property,
    Unsplittable,
    Splittable,
    BlockFormat,
}

struct Call {
    piece: PieceId,
    kind: CallType,
}

impl Call {
    fn can_split(&self) -> bool {
        matches!(self.kind, CallType::Splittable | CallType::BlockFormat)
    }
}

#[derive(Default)]
struct ChainBuilder {
    target: Option<PieceId>,
    allow_split_in_target: bool,
    single_element_target: bool,
    calls: Vec<Call>,
}

struct ChainShape {
    leading_properties: usize,
    block_call: Option<usize>,
    indent: Indent,
    cascade: bool,
}

impl ChainBuilder {
    fn initialize_target(&mut self, v: &Visitor<'_>, target: NodeId) {
        self.allow_split_in_target = v.ast.can_block_split(target);
        self.single_element_target = v.style.is_3_13_or_later && v.ast.has_single_element(target);
    }

    fn visit_target(&mut self, v: &mut Visitor<'_>, target: NodeId, context: Context) {
        self.initialize_target(v, target);
        self.target = Some(v.node_piece_in(target, context));
    }

    fn add_call(&mut self, piece: PieceId, kind: CallType) {
        self.calls.push(Call { piece, kind });
    }

    fn unwrap_call(&mut self, v: &mut Visitor<'_>, expression: NodeId) {
        if v.ast.looks_like_static_call(expression) {
            self.visit_target(v, expression, Context::None);
            return;
        }
        match *v.ast.node(expression) {
            Node::MethodInvocation(call) if call.target.is_some() => {
                if let Some(target) = call.target {
                    self.unwrap_call(v, target);
                }
                let mut kind = if v.ast.argument_list_can_split(call.argument_list) {
                    CallType::Splittable
                } else {
                    CallType::Unsplittable
                };
                let piece = v.build(|v| {
                    v.token(call.operator);
                    v.visit(call.method_name);
                    v.visit(call.type_arguments);
                    let arguments = v.build(|v| v.write_argument_list(call.argument_list));
                    if v.pieces.has_block_element(arguments) {
                        kind = CallType::BlockFormat;
                    }
                    v.add(arguments);
                });
                self.add_call(piece, kind);
            }
            Node::PropertyAccess(access) if access.target.is_some() => {
                if let Some(target) = access.target {
                    self.unwrap_call(v, target);
                }
                let piece = v.build(|v| {
                    v.token(access.operator);
                    v.visit(access.property_name);
                });
                self.add_call(piece, CallType::Property);
            }
            Node::PrefixedIdentifier(identifier) => {
                self.unwrap_call(v, identifier.prefix);
                let piece = v.build(|v| {
                    v.token(identifier.period);
                    v.visit(identifier.identifier);
                });
                self.add_call(piece, CallType::Property);
            }
            Node::FunctionExpressionInvocation(call) => {
                self.unwrap_postfix(v, expression, call.function);
            }
            Node::IndexExpression(index) if index.target.is_some() => {
                if let Some(target) = index.target {
                    self.unwrap_postfix(v, expression, target);
                }
            }
            Node::PostfixExpression(postfix) if v.ast.kind(postfix.operator) == TokenKind::Bang => {
                self.unwrap_postfix(v, expression, postfix.operand);
            }
            _ => self.visit_target(v, expression, Context::None),
        }
    }

    fn unwrap_postfix(&mut self, v: &mut Visitor<'_>, expression: NodeId, operand: NodeId) {
        self.unwrap_call(v, operand);
        if let Some(call) = self.calls.last_mut() {
            call.piece = create_postfix(v, expression, call.piece);
            return;
        }
        if v.style.is_3_13_or_later {
            self.initialize_target(v, expression);
        }
        self.target = self
            .target
            .map(|target| create_postfix(v, expression, target));
    }

    fn finish(self, v: &mut Visitor<'_>, shape: ChainShape) -> Option<PieceId> {
        let calls: Vec<PieceId> = self.calls.iter().map(|call| call.piece).collect();
        let calls = v.pieces.slice(&calls);
        Some(v.pieces.add(Kind::Chain(Box::new(Chain {
            target: self.target?,
            calls,
            leading_properties: shape.leading_properties,
            block_call: shape.block_call,
            indent: shape.indent,
            cascade: shape.cascade,
            allow_split_in_target: self.allow_split_in_target,
            single_element_target: self.single_element_target,
            is_3_7: v.style.is_3_7,
        }))))
    }
}

fn create_postfix(v: &mut Visitor<'_>, expression: NodeId, target: PieceId) -> PieceId {
    let node = *v.ast.node(expression);
    v.build(|v| {
        v.add(target);
        match node {
            Node::FunctionExpressionInvocation(call) => {
                v.visit(call.type_arguments);
                v.visit(call.argument_list);
            }
            Node::IndexExpression(index) => v.write_index_expression(&index),
            Node::PostfixExpression(postfix) => v.token(postfix.operator),
            _ => {}
        }
    })
}

impl Visitor<'_> {
    pub fn write_cascade(&mut self, cascade: &CascadeExpression) {
        let mut builder = ChainBuilder::default();
        builder.visit_target(self, cascade.target, Context::CascadeTarget);
        for &section in self.list(cascade.cascade_sections) {
            let piece = self.node_piece(section);
            let kind = match self.ast.node(section) {
                _ if matches!(self.pieces.kind(piece), Kind::LeadingComment { .. }) => {
                    CallType::Unsplittable
                }
                Node::MethodInvocation(call)
                    if call.target.is_none()
                        && self.ast.argument_list_can_split(call.argument_list) =>
                {
                    CallType::Splittable
                }
                _ => CallType::Unsplittable,
            };
            builder.add_call(piece, kind);
        }
        let block_call = match &builder.calls[..] {
            [only] if only.can_split() => Some(0),
            _ => None,
        };
        let shape = ChainShape {
            leading_properties: 0,
            block_call,
            indent: Indent::Cascade,
            cascade: true,
        };
        let Some(chain) = builder.finish(self, shape) else {
            return;
        };
        if !self
            .ast
            .cascade_allows_inline(cascade.target, cascade.cascade_sections.len())
        {
            self.pieces.pin(chain, SPLIT);
        }
        self.add(chain);
    }

    pub fn write_chain(&mut self, node: NodeId) {
        let is_cascade_target = self.context == Context::CascadeTarget;
        let mut builder = ChainBuilder::default();
        builder.unwrap_call(self, node);
        let calls = &builder.calls;
        let Some(mut last) = calls.len().checked_sub(1) else {
            if let Some(target) = builder.target {
                self.add(target);
            }
            return;
        };
        let leading_properties = calls
            .iter()
            .take_while(|call| call.kind == CallType::Property)
            .count();
        let leading_unsplittable = calls.iter().take_while(|call| !call.can_split()).count();
        if !calls[last].can_split() && last > 0 && calls[last - 1].kind == CallType::BlockFormat {
            last -= 1;
        }
        let is_block_call = leading_unsplittable == last && calls[last].can_split()
            || calls[last].kind == CallType::BlockFormat;
        let shape = ChainShape {
            leading_properties,
            block_call: is_block_call.then_some(last),
            indent: if is_cascade_target {
                Indent::Cascade
            } else {
                Indent::Expression
            },
            cascade: false,
        };
        if let Some(chain) = builder.finish(self, shape) {
            self.add(chain);
        }
    }
}
