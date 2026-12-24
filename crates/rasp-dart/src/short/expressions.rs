use super::arguments::ArgumentListVisitor;
use super::call_chain::CallChain;
use super::collections::Collection;
use super::visitor::Visitor;
use super::{cost, ext, indent};
use crate::ast::{
    AdjacentStrings, Annotation, ArgumentList, AsExpression, AssertInitializer, AssertStatement,
    BinaryExpression, CascadeExpression, ConditionalExpression, FunctionExpressionInvocation,
    IndexExpression, InstanceCreationExpression, InterpolationExpression, IsExpression,
    ListLiteral, MethodInvocation, Node, NodeId, PrefixExpression, RecordLiteral, SetOrMapLiteral,
    SwitchExpression, SwitchExpressionCase, SymbolLiteral,
};
use crate::token::{TokenId, TokenKind};

impl<'a> Visitor<'a> {
    pub(super) fn visit_expression(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::AdjacentStrings(node) => self.visit_adjacent_strings(id, node),
            Node::Annotation(node) => self.visit_annotation(node),
            Node::ArgumentList(node) => self.visit_arguments(node, true),
            Node::NamedArgument(node) => {
                self.visit_named_node(node.name, node.colon, node.argument_expression, None);
            }
            Node::AsExpression(node) => self.visit_as_expression(node),
            Node::AssignmentExpression(node) => {
                self.builder.nest_expression();
                self.visit(node.left_hand_side);
                self.visit_assignment(node.operator, node.right_hand_side, false);
                self.builder.unnest();
            }
            Node::AwaitExpression(node) => {
                self.token(node.await_keyword);
                self.space();
                self.visit(node.expression);
            }
            Node::BinaryExpression(binary) => self.visit_binary_expression(id, node, binary),
            Node::BooleanLiteral(node) => self.token(node.literal),
            Node::DoubleLiteral(node) => self.token(node.literal),
            Node::IntegerLiteral(node) => self.token(node.literal),
            Node::NullLiteral(node) => self.token(node.literal),
            Node::SimpleIdentifier(node) => self.token(node.token),
            Node::SuperExpression(node) => self.token(node.super_keyword),
            Node::ThisExpression(node) => self.token(node.this_keyword),
            Node::RethrowExpression(node) => self.token(node.rethrow_keyword),
            Node::CascadeExpression(node) => self.visit_cascade_expression(node),
            Node::ConditionalExpression(node) => self.visit_conditional_expression(id, node),
            Node::ConstructorName(node) => {
                self.visit(node.ty);
                self.token_opt(node.period);
                self.visit_opt(node.name);
            }
            Node::FunctionExpression(node) => {
                self.visit_function_body(node.type_parameters, node.parameters, node.body, |_| {});
            }
            Node::FunctionExpressionInvocation(node) => self.visit_function_invocation(node),
            Node::FunctionReference(node) => {
                self.visit(node.function);
                self.visit_opt(node.type_arguments);
            }
            Node::IndexExpression(node) => self.visit_index_expression(node),
            Node::InstanceCreationExpression(node) => self.visit_instance_creation(node),
            Node::IsExpression(node) => self.visit_is_expression(node),
            Node::ListLiteral(node) => self.visit_list_literal(node),
            Node::SetOrMapLiteral(node) => self.visit_set_or_map_literal(node),
            Node::RecordLiteral(node) => self.visit_record_literal(node),
            Node::RecordLiteralNamedField(node) => {
                self.visit_named_node(node.name, node.colon, node.field_expression, None);
            }
            Node::MapLiteralEntry(node) => {
                self.visit_map_entry(node.key, node.separator, node.value);
            }
            Node::SpreadElement(node) => {
                self.token(node.spread_operator);
                self.visit(node.expression);
            }
            Node::IfElement(node) => self.visit_if_element(node),
            Node::ForElement(node) => self.visit_for_element(node),
            Node::MethodInvocation(node) => self.visit_method_invocation(id, node),
            Node::ParenthesizedExpression(node) => self.visit_parenthesized(
                node.left_parenthesis,
                node.expression,
                node.right_parenthesis,
            ),
            Node::PatternAssignment(node) => {
                self.visit(node.pattern);
                self.visit_assignment(node.equals, node.expression, false);
            }
            Node::PostfixExpression(node) => {
                self.visit(node.operand);
                self.token(node.operator);
            }
            Node::PrefixExpression(node) => self.visit_prefix_expression(node),
            Node::PrefixedIdentifier(_) => CallChain::new(self.ast, id).visit(self),
            Node::PropertyAccess(node) => {
                if self.is_cascade_operator(node.operator) {
                    self.token(node.operator);
                    self.visit(node.property_name);
                } else {
                    CallChain::new(self.ast, id).visit(self);
                }
            }
            Node::SimpleStringLiteral(node) => self.write_string_literal(node.literal),
            Node::StringInterpolation(node) => {
                for &element in self.list(node.elements) {
                    self.visit(element);
                }
            }
            Node::InterpolationString(node) => self.write_string_literal(node.contents),
            Node::InterpolationExpression(node) => self.visit_interpolation(node),
            Node::SwitchExpression(node) => self.visit_switch_expression(node),
            Node::SwitchExpressionCase(node) => self.visit_switch_expression_case(node),
            Node::SymbolLiteral(node) => self.visit_symbol_literal(node),
            Node::ThrowExpression(node) => {
                self.token(node.throw_keyword);
                self.space();
                self.visit(node.expression);
            }
            _ => return false,
        }
        true
    }

    fn visit_adjacent_strings(&mut self, id: NodeId, node: &AdjacentStrings) {
        let nests = self.nests_adjacent_strings(id);
        self.builder.start_span();
        self.builder.start_rule();
        if nests {
            self.builder.nest_expression();
        }
        self.visit_between(self.list(node.strings), Self::split_or_newline);
        if nests {
            self.builder.unnest();
        }
        self.builder.end_rule();
        self.builder.end_span();
    }

    fn nests_adjacent_strings(&self, id: NodeId) -> bool {
        let Some(parent) = self.ast.parent(id) else {
            return true;
        };
        let is_other_string =
            |other: NodeId| other != id && ext::is_string_literal(self.node(other));
        match self.node(parent) {
            Node::ArgumentList(list) => self
                .list(list.arguments)
                .iter()
                .any(|&argument| is_other_string(argument)),
            Node::AssertStatement(AssertStatement {
                condition, message, ..
            })
            | Node::AssertInitializer(AssertInitializer {
                condition, message, ..
            }) => is_other_string(*condition) || message.is_some_and(is_other_string),
            Node::AssignmentExpression(assignment) => {
                assignment.right_hand_side != id
                    || !self.ast.parent(parent).is_some_and(|statement| {
                        matches!(self.node(statement), Node::ExpressionStatement(_))
                    })
            }
            Node::VariableDeclaration(_)
            | Node::NamedArgument(_)
            | Node::ExpressionFunctionBody(_) => false,
            _ => true,
        }
    }

    fn visit_annotation(&mut self, node: &Annotation) {
        self.token(node.at_sign);
        self.visit(node.name);
        self.builder.nest_expression();
        self.visit_opt(node.type_arguments);
        self.token_opt(node.period);
        self.visit_opt(node.constructor_name);
        if let Some(arguments) = node.arguments {
            self.visit_argument_list(arguments, false);
        }
        self.builder.unnest();
    }

    pub(super) fn visit_argument_list(&mut self, node: NodeId, nest: bool) {
        if let Node::ArgumentList(list) = self.node(node) {
            self.visit_arguments(list, nest);
        }
    }

    fn visit_arguments(&mut self, node: &ArgumentList, nest: bool) {
        let arguments = self.list(node.arguments);
        if arguments.is_empty() {
            self.token(node.left_parenthesis);
            if ext::has_comments_before(self.ast, node.right_parenthesis) {
                self.solo_zero_split();
            }
            self.token(node.right_parenthesis);
            return;
        }
        self.visit_argument_nodes(
            node.left_parenthesis,
            arguments,
            node.right_parenthesis,
            nest,
        );
    }

    fn visit_argument_nodes(
        &mut self,
        left: TokenId,
        arguments: &[NodeId],
        right: TokenId,
        nest: bool,
    ) {
        if ext::ends_with_comma(self.ast, arguments) {
            self.visit_collection(&Collection::new(left, arguments, right));
            return;
        }
        if nest {
            self.builder.nest_expression();
        }
        ArgumentListVisitor::new(self.ast, left, right, arguments).visit(self);
        if nest {
            self.builder.unnest();
        }
    }

    pub(super) fn visit_assertion(
        &mut self,
        left: TokenId,
        (condition, message): (NodeId, Option<NodeId>),
        right: TokenId,
        nest: bool,
    ) {
        match message {
            Some(message) => self.visit_argument_nodes(left, &[condition, message], right, nest),
            None => self.visit_argument_nodes(left, &[condition], right, nest),
        }
    }

    fn visit_as_expression(&mut self, node: &AsExpression) {
        self.builder.start_span();
        self.builder.nest_expression();
        self.visit(node.expression);
        self.solo_split();
        self.token(node.as_operator);
        self.space();
        self.visit(node.ty);
        self.builder.unnest();
        self.builder.end_span();
    }

    fn visit_is_expression(&mut self, node: &IsExpression) {
        self.builder.start_span();
        self.builder.nest_expression();
        self.visit(node.expression);
        self.solo_split();
        self.token(node.is_operator);
        self.token_opt(node.not_operator);
        self.space();
        self.visit(node.ty);
        self.builder.unnest();
        self.builder.end_span();
    }

    fn visit_binary_expression(&mut self, id: NodeId, node: &'a Node, binary: &BinaryExpression) {
        let nest = !self
            .ast
            .parent(id)
            .is_some_and(|parent| matches!(self.node(parent), Node::ExpressionFunctionBody(_)));
        let precedence = precedence(self.ast.kind(binary.operator));
        self.visit_infix(node, nest, |visitor, operand| match visitor.node(operand) {
            Node::BinaryExpression(inner)
                if self::precedence(visitor.ast.kind(inner.operator)) == precedence =>
            {
                Some((inner.left_operand, inner.operator, inner.right_operand))
            }
            _ => None,
        });
    }

    pub(super) fn visit_infix(
        &mut self,
        node: &'a Node,
        nest: bool,
        operands: impl Copy + Fn(&Self, NodeId) -> Option<(NodeId, TokenId, NodeId)>,
    ) {
        let (left, operator, right) = match node {
            Node::BinaryExpression(node) => (node.left_operand, node.operator, node.right_operand),
            Node::LogicalAndPattern(node) => (node.left_operand, node.operator, node.right_operand),
            Node::LogicalOrPattern(node) => (node.left_operand, node.operator, node.right_operand),
            _ => return,
        };
        self.builder.start_span();
        if nest {
            self.builder.nest_expression();
        }
        self.builder.start_lazy_rule();
        self.builder.start_block_argument_nesting();
        self.visit_operands(left, operands);
        self.visit_operator(operator);
        self.visit_operands(right, operands);
        self.builder.end_block_argument_nesting();
        if nest {
            self.builder.unnest();
        }
        self.builder.end_span();
        self.builder.end_rule();
    }

    fn visit_operator(&mut self, operator: TokenId) {
        self.space();
        self.token(operator);
        _ = self.split();
    }

    fn visit_operands(
        &mut self,
        node: NodeId,
        operands: impl Copy + Fn(&Self, NodeId) -> Option<(NodeId, TokenId, NodeId)>,
    ) {
        let mut pending = Vec::new();
        let mut first = node;
        while let Some((left, operator, right)) = operands(self, first) {
            pending.push((operator, right));
            first = left;
        }
        self.visit(first);
        while let Some((operator, right)) = pending.pop() {
            self.visit_operator(operator);
            self.visit_operands(right, operands);
        }
    }

    fn visit_cascade_expression(&mut self, node: &CascadeExpression) {
        let sections = self.list(node.cascade_sections);
        let [section] = sections else {
            self.visit_split_cascade(node.target, sections);
            return;
        };
        let target = self.node(node.target);
        let splits_with_target = !ext::is_collection_literal(target)
            && !ext::invocation_arguments(self.ast, target)
                .is_some_and(|arguments| ext::ends_with_comma(self.ast, arguments));
        let allows_inline = !matches!(
            target,
            Node::ConditionalExpression(_)
                | Node::BinaryExpression(_)
                | Node::PrefixExpression(_)
                | Node::AwaitExpression(_)
        );
        if splits_with_target {
            if allows_inline {
                self.builder.start_lazy_rule();
            } else {
                self.builder.start_lazy_hard_rule();
            }
        }
        self.visit(node.target);
        self.builder.nest_expression_now(indent::CASCADE);
        self.builder.start_block_argument_nesting();
        if !splits_with_target {
            if allows_inline {
                self.builder.start_rule();
            } else {
                self.builder.start_hard_rule();
            }
        }
        _ = self.zero_split();
        if !splits_with_target {
            self.builder.end_rule();
        }
        self.visit(*section);
        if splits_with_target {
            self.builder.end_rule();
        }
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
    }

    fn visit_split_cascade(&mut self, target: NodeId, sections: &[NodeId]) {
        let (Some(&first), Some((&last, leading))) = (sections.first(), sections.split_last())
        else {
            return;
        };
        self.builder.start_lazy_hard_rule();
        self.visit(target);
        self.builder.nest_expression_now(indent::CASCADE);
        self.builder.start_block_argument_nesting();
        self.write_comments_early(self.ast.begin(first));
        self.builder.start_block(None, false, false);
        for &section in leading {
            self.newline();
            self.visit(section);
        }
        self.write_comments_early(self.ast.begin(last));
        self.builder.end_block(true);
        self.visit(last);
        self.builder.end_rule();
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
    }

    fn write_comments_early(&mut self, token: TokenId) {
        if ext::has_comments_before(self.ast, token) {
            _ = self.write_preceding_comments(token);
            self.suppress_comments_before(token);
        }
    }

    fn visit_conditional_expression(&mut self, id: NodeId, node: &ConditionalExpression) {
        self.builder.nest_expression();
        self.builder.start_lazy_rule();
        self.visit(node.condition);
        self.builder.nest_expression_now(indent::BLOCK);
        self.builder.start_block_argument_nesting();
        self.builder.unnest();
        self.builder.start_span();
        _ = self.split();
        self.token(node.question);
        self.space();
        self.builder.nest_expression();
        self.visit(node.then_expression);
        self.builder.unnest();
        _ = self.split();
        self.token(node.colon);
        self.space();
        self.visit(node.else_expression);
        let is_nested = self
            .ast
            .parent(id)
            .is_some_and(|parent| matches!(self.node(parent), Node::ConditionalExpression(_)));
        if is_nested {
            self.builder.force_rules();
        }
        self.builder.end_rule();
        self.builder.end_span();
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
    }

    fn visit_function_invocation(&mut self, node: &FunctionExpressionInvocation) {
        self.builder.start_span();
        self.builder.nest_expression();
        self.visit(node.function);
        self.visit_opt(node.type_arguments);
        self.visit_argument_list(node.argument_list, false);
        self.builder.unnest();
        self.builder.end_span();
    }

    fn is_cascade_operator(&self, operator: TokenId) -> bool {
        matches!(
            self.ast.kind(operator),
            TokenKind::PeriodPeriod | TokenKind::QuestionPeriodPeriod
        )
    }

    fn visit_index_expression(&mut self, node: &IndexExpression) {
        self.builder.nest_expression();
        if node.period.is_some() {
            self.token_opt(node.period);
        } else {
            self.visit_opt(node.target);
        }
        self.finish_index_expression(node);
        self.builder.unnest();
    }

    pub(super) fn finish_index_expression(&mut self, node: &IndexExpression) {
        if node
            .target
            .is_some_and(|target| matches!(self.node(target), Node::IndexExpression(_)))
        {
            self.solo_zero_split();
        }
        self.builder.start_span_costing(cost::INDEX);
        self.token_opt(node.question);
        self.token(node.left_bracket);
        self.solo_zero_split();
        self.visit(node.index);
        self.token(node.right_bracket);
        self.builder.end_span();
    }

    fn visit_instance_creation(&mut self, node: &InstanceCreationExpression) {
        self.builder.start_span();
        self.token_before(node.keyword, Self::space);
        self.builder.start_span_costing(cost::CONSTRUCTOR_NAME);
        self.builder.nest_expression();
        self.visit(node.constructor_name);
        self.builder.end_span();
        self.visit_argument_list(node.argument_list, false);
        self.builder.end_span();
        self.builder.unnest();
    }

    fn visit_interpolation(&mut self, node: &InterpolationExpression) {
        self.builder.prevent_split();
        self.token(node.left_bracket);
        self.builder.start_span();
        self.visit(node.expression);
        self.builder.end_span();
        self.token_opt(node.right_bracket);
        self.builder.end_prevent_split();
    }

    fn visit_list_literal(&mut self, node: &ListLiteral) {
        self.visit_collection(&Collection {
            const_keyword: node.const_keyword,
            type_arguments: node.type_arguments,
            splits_outer: true,
            ..Collection::new(
                node.left_bracket,
                self.list(node.elements),
                node.right_bracket,
            )
        });
    }

    fn visit_set_or_map_literal(&mut self, node: &SetOrMapLiteral) {
        self.visit_collection(&Collection {
            const_keyword: node.const_keyword,
            type_arguments: node.type_arguments,
            splits_outer: true,
            ..Collection::new(
                node.left_bracket,
                self.list(node.elements),
                node.right_bracket,
            )
        });
    }

    fn visit_record_literal(&mut self, node: &RecordLiteral) {
        self.modifier(node.const_keyword);
        self.visit_collection(&Collection {
            is_record: true,
            ..Collection::new(
                node.left_parenthesis,
                self.list(node.fields),
                node.right_parenthesis,
            )
        });
    }

    pub(super) fn visit_map_entry(&mut self, key: NodeId, separator: TokenId, value: NodeId) {
        self.builder.nest_expression();
        self.visit(key);
        self.token(separator);
        self.solo_split();
        self.visit(value);
        self.builder.unnest();
    }

    fn visit_method_invocation(&mut self, id: NodeId, node: &MethodInvocation) {
        if node.target.is_some() && !ext::looks_like_static_call(self.ast, id) {
            CallChain::new(self.ast, id).visit(self);
            return;
        }
        self.builder.nest_expression();
        self.builder.start_span();
        if let Some(target) = node.target {
            self.builder.start_span_costing(cost::CONSTRUCTOR_NAME);
            self.visit(target);
            self.solo_zero_split();
        }
        self.token_opt(node.operator);
        self.visit(node.method_name);
        if node.target.is_some() {
            self.builder.end_span();
        }
        self.builder.nest_expression();
        self.visit_opt(node.type_arguments);
        self.visit_argument_list(node.argument_list, false);
        self.builder.unnest();
        self.builder.end_span();
        self.builder.unnest();
    }

    pub(super) fn visit_parenthesized(&mut self, left: TokenId, inner: NodeId, right: TokenId) {
        self.builder.nest_expression();
        self.token(left);
        self.visit(inner);
        self.builder.unnest();
        self.token(right);
    }

    fn visit_prefix_expression(&mut self, node: &PrefixExpression) {
        self.token(node.operator);
        if let Node::PrefixExpression(operand) = self.node(node.operand)
            && matches!(
                self.ast.kind(operand.operator),
                TokenKind::Minus | TokenKind::MinusMinus
            )
        {
            self.space();
        }
        self.visit(node.operand);
    }

    fn visit_switch_expression(&mut self, node: &SwitchExpression) {
        let cases = self.list(node.cases);
        let splits = ext::can_split(self.ast, cases, node.right_bracket);
        if splits {
            self.builder.start_rule();
        }
        self.visit_switch_value(
            node.switch_keyword,
            node.left_parenthesis,
            node.expression,
            node.right_parenthesis,
        );
        self.token(node.left_bracket);
        if !splits {
            self.token(node.right_bracket);
            return;
        }
        self.builder.start_block(None, true, !cases.is_empty());
        self.visit_comma_separated(node.cases, Self::soft_split);
        let force_split = ext::ends_with_comma(self.ast, cases)
            || ext::contains_line_comments(self.ast, cases)
            || ext::has_line_comment_before(self.ast, node.right_bracket);
        self.end_body(node.right_bracket, force_split);
    }

    fn visit_switch_expression_case(&mut self, node: &SwitchExpressionCase) {
        let Node::GuardedPattern(guarded) = self.node(node.guarded_pattern) else {
            return;
        };
        let mut branches = Vec::new();
        let mut operators = Vec::new();
        self.flatten_or_pattern(guarded.pattern, &mut branches, &mut operators);
        self.builder.start_lazy_rule();
        for (&branch, &operator) in branches.iter().zip(&operators) {
            self.visit(branch);
            self.visit_operator(operator);
        }
        self.builder.nest(indent::BLOCK);
        if guarded.when_clause.is_some() {
            self.builder.start_lazy_rule();
            self.builder.nest(indent::BLOCK);
        }
        self.visit_opt(branches.last().copied());
        if let Some(when_clause) = guarded.when_clause {
            _ = self.split();
            self.builder.start_block_argument_nesting();
            self.visit_when_clause(when_clause);
            self.builder.end_block_argument_nesting();
            self.builder.unnest();
            self.builder.end_rule();
        }
        self.space();
        self.token(node.arrow);
        _ = self.split();
        self.builder.end_rule();
        self.builder.start_block_argument_nesting();
        self.visit(node.expression);
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
    }

    fn flatten_or_pattern(
        &self,
        pattern: NodeId,
        branches: &mut Vec<NodeId>,
        operators: &mut Vec<TokenId>,
    ) {
        if let Node::LogicalOrPattern(or) = self.node(pattern) {
            self.flatten_or_pattern(or.left_operand, branches, operators);
            operators.push(or.operator);
            self.flatten_or_pattern(or.right_operand, branches, operators);
        } else {
            branches.push(pattern);
        }
    }

    fn visit_symbol_literal(&mut self, node: &SymbolLiteral) {
        self.token(node.pound_sign);
        for &component in self.ast.token_list(node.components) {
            let previous = self.ast.previous(component);
            if self.ast.kind(previous) == TokenKind::Period {
                self.token(previous);
            }
            self.token(component);
        }
    }
}

const fn precedence(operator: TokenKind) -> u8 {
    match operator {
        TokenKind::QuestionQuestion => 4,
        TokenKind::BarBar => 5,
        TokenKind::AmpAmp => 6,
        TokenKind::EqEq | TokenKind::BangEq | TokenKind::EqEqEq | TokenKind::BangEqEq => 7,
        TokenKind::Lt | TokenKind::Gt | TokenKind::LtEq | TokenKind::GtEq => 8,
        TokenKind::Bar => 9,
        TokenKind::Caret => 10,
        TokenKind::Amp => 11,
        TokenKind::LtLt | TokenKind::GtGt | TokenKind::GtGtGt => 12,
        TokenKind::Plus | TokenKind::Minus => 13,
        TokenKind::Star | TokenKind::Slash | TokenKind::TildeSlash | TokenKind::Percent => 14,
        _ => 0,
    }
}
