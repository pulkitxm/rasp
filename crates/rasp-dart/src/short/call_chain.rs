use super::arena::{RuleId, narrow};
use super::arguments::ArgumentListVisitor;
use super::cost;
use super::ext;
use super::rule::Rule;
use super::visitor::Visitor;
use crate::ast::{Ast, MethodInvocation, Node, NodeId};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, Debug)]
enum SelectorKind {
    Method(MethodInvocation),
    Property { operator: TokenId, name: NodeId },
}

#[derive(Debug)]
struct Selector {
    kind: SelectorKind,
    postfixes: Vec<NodeId>,
}

impl Selector {
    const fn is_property(&self) -> bool {
        matches!(self.kind, SelectorKind::Property { .. })
    }

    fn is_block_call(&self, ast: &Ast) -> bool {
        let SelectorKind::Method(call) = self.kind else {
            return false;
        };
        let Node::ArgumentList(list) = ast.node(call.argument_list) else {
            return false;
        };
        ArgumentListVisitor::new(
            ast,
            list.left_parenthesis,
            list.right_parenthesis,
            ast.list(list.arguments),
        )
        .has_block_arguments()
    }
}

#[derive(Debug)]
pub(super) struct CallChain {
    target: NodeId,
    properties: Vec<Selector>,
    calls: Vec<Selector>,
    block_calls: Option<Vec<Selector>>,
    hanging_call: Option<Selector>,
    rule_enabled: bool,
    span_ended: bool,
    property_rule: Option<RuleId>,
}

impl CallChain {
    pub(super) fn new(ast: &Ast, node: NodeId) -> Self {
        let mut properties = Vec::new();
        let target = unwrap_target(ast, node, &mut properties);
        let leading = if matches!(
            ast.node(unwrap_null_assertion(ast, target)),
            Node::SimpleIdentifier(_)
        ) {
            properties
                .iter()
                .position(|selector| !selector.is_property())
                .unwrap_or(properties.len())
        } else {
            0
        };
        let mut calls = properties.split_off(leading);
        let mut block_calls = None;
        let mut hanging_call = None;
        if let Some(first) = calls.iter().position(|call| call.is_block_call(ast)) {
            let last = calls[first..]
                .iter()
                .position(|call| !call.is_block_call(ast))
                .map_or(calls.len(), |length| first + length);
            if last + 1 >= calls.len() {
                if last < calls.len() {
                    hanging_call = calls.pop();
                }
                block_calls = Some(calls.split_off(first));
            }
        }
        Self {
            target,
            properties,
            calls,
            block_calls,
            hanging_call,
            rule_enabled: false,
            span_ended: false,
            property_rule: None,
        }
    }

    pub(super) fn visit(&mut self, visitor: &mut Visitor<'_>) {
        visitor.builder.nest_expression();
        visitor.builder.start_span();

        let split_on_target = forces_split(visitor.ast, self.target);
        if split_on_target {
            if self.properties.len() > 1 {
                let rule = self.add_property_rule(visitor);
                visitor.builder.start_existing_lazy_rule(rule);
            } else {
                self.enable_rule(visitor, true);
            }
        }
        visitor.visit(self.target);
        self.write_properties(visitor, split_on_target);

        if self.calls.len() > 1 {
            visitor.builder.start_block_argument_nesting();
        }
        let calls = std::mem::take(&mut self.calls);
        for (i, call) in calls.iter().enumerate() {
            self.enable_rule(visitor, false);
            _ = visitor.zero_split();
            let is_last = i + 1 == calls.len();
            self.write(visitor, call, is_last, calls.len() == 1);
        }
        if calls.len() > 1 {
            visitor.builder.end_block_argument_nesting();
        }

        if let Some(block_calls) = self.block_calls.take() {
            self.enable_rule(visitor, false);
            _ = visitor.zero_split();
            self.disable_rule(visitor);
            for call in &block_calls {
                self.write(visitor, call, false, false);
            }
            if let Some(call) = self.hanging_call.take() {
                self.write(visitor, &call, false, false);
            }
        }
        self.disable_rule(visitor);
        self.end_span(visitor);
        visitor.builder.unnest();
    }

    fn add_property_rule(&mut self, visitor: &mut Visitor<'_>) -> RuleId {
        let count = narrow(self.properties.len());
        let rule = visitor
            .builder
            .add_rule(Rule::positional(None, count, 0, 0));
        self.property_rule = Some(rule);
        rule
    }

    fn write_properties(&mut self, visitor: &mut Visitor<'_>, split_on_target: bool) {
        let properties = std::mem::take(&mut self.properties);
        if let [property] = &properties[..] {
            visitor.solo_zero_split();
            self.write(visitor, property, false, false);
        } else if !properties.is_empty() {
            if !split_on_target {
                let rule = visitor.builder.add_rule(Rule::positional(
                    None,
                    narrow(properties.len()),
                    0,
                    0,
                ));
                self.property_rule = Some(rule);
                visitor.builder.start_existing_rule(rule);
            }
            for property in &properties {
                let split = visitor.zero_split();
                if let Some(rule) = self.property_rule {
                    visitor.builder.arena.before_argument(rule, split);
                }
                self.write(visitor, property, false, false);
            }
            visitor.builder.end_rule();
        }
        self.properties = properties;
    }

    fn write(
        &mut self,
        visitor: &mut Visitor<'_>,
        selector: &Selector,
        is_last_call: bool,
        is_only_call: bool,
    ) {
        match selector.kind {
            SelectorKind::Property { operator, name } => {
                visitor.token(operator);
                visitor.visit(name);
            }
            SelectorKind::Method(call) => {
                visitor.token_opt(call.operator);
                visitor.visit(call.method_name);
                self.before_method_arguments(visitor, is_last_call, is_only_call);
                visitor.builder.nest_expression();
                visitor.visit_opt(call.type_arguments);
                visitor.visit_argument_list(call.argument_list, false);
                visitor.builder.unnest();
            }
        }
        visitor.builder.nest_expression();
        for &postfix in &selector.postfixes {
            match visitor.ast.node(postfix) {
                Node::FunctionExpressionInvocation(call) => {
                    visitor.solo_zero_split();
                    visitor.visit_opt(call.type_arguments);
                    visitor.visit_argument_list(call.argument_list, true);
                }
                Node::IndexExpression(index) => visitor.finish_index_expression(index),
                Node::PostfixExpression(postfix) => visitor.token(postfix.operator),
                _ => {}
            }
        }
        visitor.builder.unnest();
    }

    fn before_method_arguments(
        &mut self,
        visitor: &mut Visitor<'_>,
        is_last_call: bool,
        is_only_call: bool,
    ) {
        if self.block_calls.is_some() {
            return;
        }
        if is_last_call {
            self.disable_rule(visitor);
        }
        if is_only_call
            && self.properties.is_empty()
            && matches!(visitor.ast.node(self.target), Node::SimpleIdentifier(_))
        {
            self.end_span(visitor);
        }
    }

    fn disable_rule(&mut self, visitor: &mut Visitor<'_>) {
        if std::mem::take(&mut self.rule_enabled) {
            visitor.builder.end_rule();
        }
    }

    fn enable_rule(&mut self, visitor: &mut Visitor<'_>, lazy: bool) {
        if self.rule_enabled {
            return;
        }
        let rule = visitor.builder.add_rule(Rule::simple(cost::NORMAL));
        if let Some(properties) = self.property_rule {
            visitor
                .builder
                .arena
                .add_named_constraints(properties, rule);
        }
        if lazy {
            visitor.builder.start_existing_lazy_rule(rule);
        } else {
            visitor.builder.start_existing_rule(rule);
        }
        self.rule_enabled = true;
    }

    fn end_span(&mut self, visitor: &mut Visitor<'_>) {
        if !std::mem::replace(&mut self.span_ended, true) {
            visitor.builder.end_span();
        }
    }
}

fn forces_split(ast: &Ast, expression: NodeId) -> bool {
    let mut expression = expression;
    while let Node::ParenthesizedExpression(parenthesized) = ast.node(expression) {
        expression = parenthesized.expression;
    }
    let node = ast.node(expression);
    if ext::is_collection_literal(node) {
        return false;
    }
    if let Node::FunctionExpression(function) = node {
        return ext::block_statements(ast, function.body)
            .is_some_and(|statements| statements.is_empty());
    }
    let Some(&argument) = ext::invocation_arguments(ast, node).and_then(<[NodeId]>::last) else {
        return true;
    };
    ext::comma_after(ast, argument).is_none()
        && forces_split(ast, ext::argument_expression(ast, argument))
}

fn is_null_assertion(ast: &Ast, operator: TokenId) -> bool {
    ast.kind(operator) == TokenKind::Bang
}

fn unwrap_null_assertion(ast: &Ast, expression: NodeId) -> NodeId {
    match ast.node(expression) {
        Node::PostfixExpression(postfix) if is_null_assertion(ast, postfix.operator) => {
            postfix.operand
        }
        _ => expression,
    }
}

fn unwrap_target(ast: &Ast, node: NodeId, calls: &mut Vec<Selector>) -> NodeId {
    let mut steps = Vec::new();
    let mut target = node;
    while !ext::looks_like_static_call(ast, target)
        && let Some((inner, kind)) = unwrap_once(ast, target)
    {
        steps.push((target, kind));
        target = inner;
    }
    for (node, kind) in steps.into_iter().rev() {
        match kind {
            Some(kind) => calls.push(Selector {
                kind,
                postfixes: Vec::new(),
            }),
            None => match calls.last_mut() {
                Some(call) => call.postfixes.push(node),
                None => target = node,
            },
        }
    }
    target
}

fn unwrap_once(ast: &Ast, node: NodeId) -> Option<(NodeId, Option<SelectorKind>)> {
    match ast.node(node) {
        Node::MethodInvocation(call) => Some((call.target?, Some(SelectorKind::Method(*call)))),
        Node::PropertyAccess(access) => Some((
            access.target?,
            Some(SelectorKind::Property {
                operator: access.operator,
                name: access.property_name,
            }),
        )),
        Node::PrefixedIdentifier(prefixed) => Some((
            prefixed.prefix,
            Some(SelectorKind::Property {
                operator: prefixed.period,
                name: prefixed.identifier,
            }),
        )),
        Node::IndexExpression(index) => Some((index.target?, None)),
        Node::FunctionExpressionInvocation(call) => Some((call.function, None)),
        Node::PostfixExpression(postfix) if is_null_assertion(ast, postfix.operator) => {
            Some((postfix.operand, None))
        }
        _ => None,
    }
}
