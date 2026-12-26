use super::rule::Rule;
use super::visitor::Visitor;
use super::{cost, ext, indent};
use crate::ast::{ForElement, IfElement, Node, NodeId};
use crate::token::TokenId;

#[derive(Clone, Copy, Debug)]
pub(super) struct Collection<'n> {
    pub(super) left: TokenId,
    pub(super) elements: &'n [NodeId],
    pub(super) right: TokenId,
    pub(super) const_keyword: Option<TokenId>,
    pub(super) type_arguments: Option<NodeId>,
    pub(super) splits_outer: bool,
    pub(super) is_record: bool,
}

impl<'n> Collection<'n> {
    pub(super) const fn new(left: TokenId, elements: &'n [NodeId], right: TokenId) -> Self {
        Self {
            left,
            elements,
            right,
            const_keyword: None,
            type_arguments: None,
            splits_outer: false,
            is_record: false,
        }
    }
}

impl<'a> Visitor<'a> {
    pub(super) fn visit_collection(&mut self, collection: &Collection<'_>) {
        self.modifier(collection.const_keyword);
        if let Some(type_arguments) = collection.type_arguments {
            self.visit_literal_type_arguments(type_arguments);
        }
        let elements = collection.elements;
        if elements.is_empty() {
            if ext::has_comments_before(self.ast, collection.right) {
                self.begin_body(collection.left, false);
                self.end_body(collection.right, false);
            } else {
                self.token(collection.left);
                self.token(collection.right);
            }
            return;
        }
        if collection.splits_outer {
            self.collection_splits.fill(true);
            self.collection_splits.push(false);
        }
        self.begin_body(collection.left, false);
        if ext::contains_line_comments(self.ast, elements)
            || ext::has_line_comment_before(self.ast, collection.right)
        {
            self.visit_elements_by_line(elements);
        } else {
            for (i, &element) in elements.iter().enumerate() {
                _ = self.builder.split(false, i > 0);
                self.visit(element);
                self.write_comma_after(element);
            }
        }
        let mut force = false;
        if collection.splits_outer {
            force = self.collection_splits.pop().unwrap_or(false);
        }
        let is_single_record = collection.is_record && elements.len() == 1;
        if ext::ends_with_comma(self.ast, elements) && !is_single_record {
            force = true;
        }
        self.end_body(collection.right, force);
    }

    fn visit_literal_type_arguments(&mut self, type_arguments: NodeId) {
        let Node::TypeArgumentList(list) = self.node(type_arguments) else {
            return;
        };
        self.builder.start_span();
        self.builder.nest_expression();
        self.token(list.left_bracket);
        _ = self
            .builder
            .start_new_rule(Rule::simple(cost::TYPE_ARGUMENT));
        let arguments = self.list(list.arguments);
        for (i, &argument) in arguments.iter().enumerate() {
            self.visit(argument);
            if i + 1 < arguments.len() {
                self.write_comma_after(argument);
                _ = self.split();
            }
        }
        self.token(list.right_bracket);
        self.builder.end_rule();
        self.builder.unnest();
        self.builder.end_span();
    }

    fn visit_elements_by_line(&mut self, elements: &[NodeId]) {
        let ast = self.ast;
        let mut line_rule = self.builder.start_new_lazy_rule(Rule::type_argument());
        for &element in elements {
            let begin = ast.begin(element);
            let previous_end = ast.token(ast.previous(begin)).end;
            if ast.line(previous_end) == ast.line(ast.token(begin).offset) {
                let split = self.split();
                self.builder.arena.before_argument(line_rule, split);
            } else {
                self.one_or_two_newlines();
                self.builder.end_rule();
                line_rule = self.builder.start_new_lazy_rule(Rule::type_argument());
            }
            self.visit(element);
            self.write_comma_after(element);
        }
        self.builder.end_rule();
    }

    pub(super) fn visit_for_element(&mut self, node: &ForElement) {
        let is_spread = ext::spread_collection_bracket(self.ast, node.body).is_some();
        self.builder.nest_expression();
        self.token_before(node.await_keyword, Self::space);
        self.token(node.for_keyword);
        self.space();
        self.token(node.left_parenthesis);
        self.builder.start_rule();
        self.builder.start_rule();
        self.visit(node.for_loop_parts);
        self.token(node.right_parenthesis);
        self.builder.end_rule();
        self.builder.unnest();
        self.visit_element_body(node.body, is_spread);
        if ext::is_control_flow_element(self.node(node.body)) {
            self.builder.force_rules();
        }
        self.builder.end_rule();
    }

    fn visit_element_body(&mut self, body: NodeId, is_spread: bool) {
        self.builder.nest_expression_now(indent::BLOCK);
        if is_spread {
            self.space();
        } else {
            _ = self.split();
            self.builder.start_block_argument_nesting();
        }
        self.visit(body);
        if !is_spread {
            self.builder.end_block_argument_nesting();
        }
        self.builder.unnest();
    }

    pub(super) fn visit_if_element(&mut self, node: &'a IfElement) {
        let mut elements = vec![node];
        let mut last_else = node.else_element;
        while let Some(next) = last_else
            && let Node::IfElement(element) = self.node(next)
        {
            elements.push(element);
            last_else = element.else_element;
        }

        let ast = self.ast;
        let spread_rule = self.builder.add_rule(Rule::simple(cost::NORMAL));
        let mut mark_spread = |element: NodeId| {
            let bracket = ext::spread_collection_bracket(ast, element);
            if let Some(bracket) = bracket {
                self.before_block(bracket, spread_rule, None);
            }
            bracket.is_some()
        };
        let then_spreads: Vec<bool> = elements
            .iter()
            .map(|element| mark_spread(element.then_element))
            .collect();
        let else_spreads = last_else.is_some_and(mark_spread);

        self.builder.start_lazy_rule();
        let mut has_inner_control_flow = false;
        for (i, (element, &is_spread)) in elements.iter().zip(&then_spreads).enumerate() {
            self.visit_if_condition(
                (element.if_keyword, element.left_parenthesis),
                element.expression,
                element.case_clause,
                element.right_parenthesis,
            );
            self.visit_element_body(element.then_element, is_spread);
            has_inner_control_flow |= ext::is_control_flow_element(self.node(element.then_element));
            if element.else_element.is_some() {
                if is_spread {
                    self.space();
                } else {
                    _ = self.split();
                }
                self.token_opt(element.else_keyword);
                if i + 1 < elements.len() {
                    self.space();
                }
            }
        }
        if let Some(last_else) = last_else {
            self.visit_element_body(last_else, else_spreads);
            has_inner_control_flow |= ext::is_control_flow_element(self.node(last_else));
        }
        if has_inner_control_flow {
            self.builder.force_rules();
        }
        self.builder.end_rule();
    }
}
