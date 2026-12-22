use crate::ast::{
    ClassDeclaration, ClassTypeAlias, ConditionalExpression, Configuration, ConstructorDeclaration,
    FormalParameterList, MapLiteralEntry, Node, NodeId, ObjectPattern, PrimaryConstructorBody,
    RecordTypeAnnotation, TypeParameter, VariableDeclarationList,
};
use crate::token::{TokenId, TokenKind};

use super::control_flow::Loop;
use super::factory::{
    Assignment, Bracketed, Collection, Condition, Function, FunctionType, Import, ListOptions,
    Operation, Parameter,
};
use super::list_builder::ListBuilder;
use super::piece::{Commas, Constructor, Kind, ListStyle, PieceId};
use super::sequence_builder::SequenceBuilder;
use super::state::{Indent, SPLIT};
use super::type_builder::{Application, TypeHeader};
use super::writer::{Context, Visitor};

fn binary_operands(node: &Node) -> Option<Operation> {
    match node {
        Node::BinaryExpression(node) => {
            Some((node.left_operand, node.operator, node.right_operand))
        }
        _ => None,
    }
}

fn and_operands(node: &Node) -> Option<Operation> {
    match node {
        Node::LogicalAndPattern(node) => {
            Some((node.left_operand, node.operator, node.right_operand))
        }
        _ => None,
    }
}

fn or_operands(node: &Node) -> Option<Operation> {
    match node {
        Node::LogicalOrPattern(node) => {
            Some((node.left_operand, node.operator, node.right_operand))
        }
        _ => None,
    }
}

impl<'a> Visitor<'a> {
    pub fn visit_node(&mut self, node: NodeId, context: Context) {
        let previous_context = std::mem::replace(&mut self.context, context);
        let first_token = self.ast.begin(node);
        if self.ast.has_comments_before(first_token) {
            let comments = self.take_comments_before(first_token);
            let piece = self.build(|v| v.write_node(node));
            let piece = self.with_leading_comments(comments, piece);
            self.add(piece);
        } else {
            self.write_node(node);
        }
        self.context = previous_context;
    }

    fn bracketed(
        &self,
        left: TokenId,
        elements: crate::ast::NodeList,
        right: TokenId,
    ) -> Bracketed<'a> {
        Bracketed {
            left_bracket: left,
            elements: self.list(elements),
            right_bracket: right,
        }
    }

    fn write_node(&mut self, id: NodeId) {
        let node = *self.ast.node(id);
        let handled = self.write_simple(&node)
            || self.write_expression(id, &node)
            || self.write_pattern(id, &node)
            || self.write_statement(&node)
            || self.write_declaration(id, &node)
            || self.write_type_node(&node);
        if !handled {
            self.fail(format!("unexpected {}", node.name()));
        }
    }

    fn write_simple(&mut self, node: &Node) -> bool {
        match node {
            Node::SimpleIdentifier(node) => self.token(node.token),
            Node::NamedType(node) => {
                self.write_import_prefix(node.import_prefix);
                self.token(node.name);
                self.visit(node.type_arguments);
                self.token(node.question);
            }
            Node::SimpleStringLiteral(literal) => {
                let lexeme = self.ast.lexeme(literal.literal);
                let text = lexeme.strip_prefix('r').unwrap_or(lexeme);
                if text.starts_with("'''") || text.starts_with("\"\"\"") {
                    self.multiline_token(literal.literal, true);
                } else {
                    self.soft_token(literal.literal);
                }
            }
            Node::BooleanLiteral(node) => self.token(node.literal),
            Node::DoubleLiteral(node) => self.token(node.literal),
            Node::IntegerLiteral(node) => self.token(node.literal),
            Node::NullLiteral(node) => self.token(node.literal),
            Node::SuperExpression(node) => self.token(node.super_keyword),
            Node::ThisExpression(node) => self.token(node.this_keyword),
            Node::RethrowExpression(node) => self.token(node.rethrow_keyword),
            Node::Label(node) => {
                self.token(node.name);
                self.token(node.colon);
            }
            Node::LabelReference(node) => self.token(node.name),
            Node::ScriptTag(node) => self.token(node.script_tag),
            Node::DottedName(node) => {
                for &token in self.ast.token_list(node.tokens) {
                    self.token(token);
                }
            }
            Node::SymbolLiteral(node) => {
                self.token(node.pound_sign);
                for (index, &component) in self.ast.token_list(node.components).iter().enumerate() {
                    if index > 0 {
                        self.token(self.ast.previous(component));
                    }
                    self.token(component);
                }
            }
            Node::CatchClauseParameter(node) => self.token(node.name),
            Node::EmptyFunctionBody(node) => self.token(node.semicolon),
            Node::EmptyStatement(node) => self.token(node.semicolon),
            Node::AssignedVariablePattern(node) => self.token(node.name),
            Node::ConstructorSelector(node) => {
                self.token(node.period);
                self.visit(node.name);
            }
            Node::PrimaryConstructorName(node) => {
                self.token(node.period);
                self.token(node.name);
            }
            _ => return false,
        }
        true
    }

    fn write_import_prefix(&mut self, prefix: Option<NodeId>) {
        if let Some(prefix) = prefix
            && let Node::ImportPrefixReference(prefix) = *self.ast.node(prefix)
        {
            self.token(prefix.name);
            self.token(prefix.period);
        }
    }

    fn write_constructor_type(&mut self, ty: NodeId, include_question: bool) {
        if let Node::NamedType(ty) = *self.ast.node(ty) {
            self.write_import_prefix(ty.import_prefix);
            self.token(ty.name);
            self.visit(ty.type_arguments);
            if include_question {
                self.token(ty.question);
            }
        } else {
            self.fail("unexpected constructor type");
        }
    }

    fn write_expression(&mut self, id: NodeId, node: &Node) -> bool {
        match node {
            Node::AdjacentStrings(node) => {
                let indent = if self.style.is_3_7 {
                    self.ast.indents_adjacent_strings_3_7(id)
                } else {
                    self.ast.indents_adjacent_strings(id)
                };
                let operands: Vec<PieceId> = self
                    .list(node.strings)
                    .iter()
                    .map(|&string| self.node_piece(string))
                    .collect();
                let piece =
                    self.infix_piece(&operands, if indent { Indent::Infix } else { Indent::None });
                self.pieces.pin(piece, SPLIT);
                self.add(piece);
            }
            Node::ArgumentList(_) => self.write_argument_list(id),
            Node::AsExpression(node) => {
                self.write_type_test(node.expression, [Some(node.as_operator), None], node.ty);
            }
            Node::IsExpression(node) => self.write_type_test(
                node.expression,
                [Some(node.is_operator), node.not_operator],
                node.ty,
            ),
            Node::AssignmentExpression(node) => {
                self.write_assignment(node.left_hand_side, node.operator, node.right_hand_side);
            }
            Node::AwaitExpression(node) => {
                self.write_prefix(Some(node.await_keyword), Some(node.expression), true);
            }
            Node::BinaryExpression(_) => {
                let indent = !self.style.is_3_7 || self.context != Context::Assignment;
                self.write_infix_chain(id, binary_operands, indent);
            }
            Node::CascadeExpression(node) => self.write_cascade(node),
            Node::ConditionalExpression(node) => self.write_conditional(node),
            Node::ConstructorName(node) => {
                self.write_constructor_type(node.ty, true);
                if node.name.is_some() {
                    self.token(node.period);
                    self.visit(node.name);
                }
            }
            Node::ConstructorReference(node) => self.visit(node.constructor_name),
            Node::DotShorthandConstructorInvocation(node) => {
                self.modifier(node.const_keyword);
                self.token(node.period);
                self.visit(node.constructor_name);
                self.visit(node.type_arguments);
                self.visit(node.argument_list);
            }
            Node::DotShorthandInvocation(node) => {
                self.token(node.period);
                self.visit(node.member_name);
                self.visit(node.type_arguments);
                self.visit(node.argument_list);
            }
            Node::DotShorthandPropertyAccess(node) => {
                self.token(node.period);
                self.visit(node.property_name);
            }
            Node::FunctionExpression(node) => self.write_function(
                &Function {
                    type_parameters: node.type_parameters,
                    parameters: node.parameters,
                    ..Function::default()
                },
                node.body,
            ),
            Node::FunctionExpressionInvocation(node) => {
                self.visit(node.function);
                self.visit(node.type_arguments);
                self.visit(node.argument_list);
            }
            Node::FunctionReference(node) => {
                self.visit(node.function);
                self.visit(node.type_arguments);
            }
            Node::IndexExpression(node) => {
                self.visit(node.target);
                self.write_index_expression(node);
            }
            Node::InstanceCreationExpression(node) => {
                self.modifier(node.keyword);
                if let Node::ConstructorName(name) = *self.ast.node(node.constructor_name) {
                    self.write_constructor_type(name.ty, false);
                    if name.name.is_some() {
                        self.token(name.period);
                        self.visit(name.name);
                    }
                } else {
                    self.fail("unexpected constructor name");
                }
                self.visit(node.argument_list);
            }
            _ => return self.write_expression_part(id, node),
        }
        true
    }

    fn write_expression_part(&mut self, id: NodeId, node: &Node) -> bool {
        match node {
            Node::ListLiteral(node) => self.write_collection(
                self.bracketed(node.left_bracket, node.elements, node.right_bracket),
                Self::literal(node.const_keyword, node.type_arguments),
            ),
            Node::SetOrMapLiteral(node) => self.write_collection(
                self.bracketed(node.left_bracket, node.elements, node.right_bracket),
                Self::literal(node.const_keyword, node.type_arguments),
            ),
            Node::RecordLiteral(node) => self.write_record(
                self.bracketed(node.left_parenthesis, node.fields, node.right_parenthesis),
                node.const_keyword,
                true,
            ),
            Node::MapLiteralEntry(node) => self.write_map_entry(node),
            Node::SpreadElement(node) => {
                self.write_prefix(Some(node.spread_operator), Some(node.expression), false);
            }
            Node::NullAwareElement(node) => {
                self.write_prefix(Some(node.question), Some(node.value), false);
            }
            Node::IfElement(node) => self.write_if_element(node),
            Node::ForElement(node) => self.write_for(&Loop {
                await_keyword: node.await_keyword,
                keyword: node.for_keyword,
                left_parenthesis: node.left_parenthesis,
                parts: node.for_loop_parts,
                right_parenthesis: node.right_parenthesis,
                body: node.body,
                has_block_body: self.ast.spread_collection(node.body).is_some(),
                force_split_body: self.ast.is_control_flow_element(node.body),
            }),
            Node::MethodInvocation(node) => {
                if node.target.is_none() || self.ast.looks_like_static_call(id) {
                    self.visit(node.target);
                    self.token(node.operator);
                    self.visit(node.method_name);
                    self.visit(node.type_arguments);
                    self.visit(node.argument_list);
                } else {
                    self.write_chain(id);
                }
            }
            Node::PropertyAccess(node) => {
                if node.target.is_none() {
                    self.token(node.operator);
                    self.visit(node.property_name);
                } else {
                    self.write_chain(id);
                }
            }
            Node::PrefixedIdentifier(_) => self.write_chain(id),
            Node::NamedArgument(node) => self.write_token_assignment(
                node.name,
                Assignment {
                    operator: node.colon,
                    right: node.argument_expression,
                    right_context: Context::NamedExpression,
                },
            ),
            Node::RecordLiteralNamedField(node) => self.write_token_assignment(
                node.name,
                Assignment {
                    operator: node.colon,
                    right: node.field_expression,
                    right_context: Context::NamedExpression,
                },
            ),
            Node::ParenthesizedExpression(node) => self.write_parenthesized(
                node.left_parenthesis,
                node.expression,
                node.right_parenthesis,
            ),
            Node::PatternAssignment(node) => {
                self.write_assignment(node.pattern, node.equals, node.expression);
            }
            Node::PostfixExpression(node) => {
                self.visit(node.operand);
                self.token(node.operator);
            }
            Node::PrefixExpression(node) => {
                let is_minus = |token| {
                    matches!(
                        self.ast.kind(token),
                        TokenKind::Minus | TokenKind::MinusMinus
                    )
                };
                let space = is_minus(node.operator)
                    && matches!(
                        self.ast.node(node.operand),
                        Node::PrefixExpression(inner) if is_minus(inner.operator)
                    );
                self.write_prefix(Some(node.operator), Some(node.operand), space);
            }
            Node::StringInterpolation(node) => {
                let context = if self.ast.is_multiline_string(id) {
                    Context::MultilineStringInterpolation
                } else {
                    Context::None
                };
                for &element in self.list(node.elements) {
                    self.visit_in(element, context);
                }
            }
            Node::InterpolationString(node) => {
                if self.context == Context::MultilineStringInterpolation {
                    self.multiline_token(node.contents, false);
                } else {
                    self.token(node.contents);
                }
            }
            Node::InterpolationExpression(node) => {
                let piece = self.build(|v| {
                    v.token(node.left_bracket);
                    v.visit(node.expression);
                    v.token(node.right_bracket);
                });
                self.pieces.prevent_splits(piece);
                if self.style.is_3_7 {
                    self.add(piece);
                } else {
                    self.add_piece(Kind::Grouping(piece));
                }
            }
            Node::SwitchExpression(node) => self.write_switch_expression(node),
            Node::SwitchExpressionCase(node) => self.write_switch_expression_case(node),
            Node::ThrowExpression(node) => {
                self.write_prefix(Some(node.throw_keyword), Some(node.expression), true);
            }
            Node::TypeLiteral(node) => self.visit(node.ty),
            _ => return false,
        }
        true
    }

    fn literal(const_keyword: Option<TokenId>, type_arguments: Option<NodeId>) -> Collection {
        Collection {
            const_keyword,
            type_arguments,
            options: ListOptions {
                preserve_newlines: true,
                ..ListOptions::default()
            },
            split_eagerly: true,
        }
    }

    fn write_map_entry(&mut self, node: &MapLiteralEntry) {
        if self.style.is_3_7 {
            self.write_assignment(node.key, node.separator, node.value);
            return;
        }
        let left = self.build(|v| {
            v.token(node.key_question);
            v.visit(node.key);
            v.token(node.separator);
        });
        let right = self.build(|v| {
            v.token(node.value_question);
            v.visit(node.value);
        });
        let piece = self.assign_piece(left, right);
        self.add(piece);
    }

    fn write_conditional(&mut self, node: &ConditionalExpression) {
        let is_nested = self.context == Context::ConditionalBranch
            || [node.then_expression, node.else_expression]
                .iter()
                .any(|&branch| matches!(self.ast.node(branch), Node::ConditionalExpression(_)));
        let mut operands = vec![self.node_piece(node.condition)];
        let mut conditional = *node;
        loop {
            self.add_branch(
                &mut operands,
                conditional.question,
                conditional.then_expression,
            );
            if let Node::ConditionalExpression(next) = *self.ast.node(conditional.else_expression) {
                self.add_branch(&mut operands, conditional.colon, next.condition);
                conditional = next;
            } else {
                self.add_branch(
                    &mut operands,
                    conditional.colon,
                    conditional.else_expression,
                );
                break;
            }
        }
        let piece = self.conditional_piece(&operands);
        if is_nested {
            self.pieces.pin(piece, SPLIT);
        }
        self.add(piece);
    }

    fn add_branch(&mut self, operands: &mut Vec<PieceId>, operator: TokenId, operand: NodeId) {
        if !self.style.is_3_7 {
            let comments = self.take_comments_before(operator);
            operands.extend_from_slice(self.pieces.list(comments));
        }
        operands.push(self.build(|v| {
            v.token(operator);
            v.space();
            v.visit_in(operand, Context::ConditionalBranch);
        }));
    }

    fn write_pattern(&mut self, id: NodeId, node: &Node) -> bool {
        match node {
            Node::CastPattern(node) => self.write_infix(
                node.pattern,
                [Some(node.as_token), None],
                node.ty,
                Indent::Infix,
            ),
            Node::ConstantPattern(node) => {
                if self.style.is_3_7 {
                    self.write_prefix(node.const_keyword, Some(node.expression), true);
                } else {
                    self.modifier(node.const_keyword);
                    self.visit(node.expression);
                }
            }
            Node::DeclaredVariablePattern(node) => {
                self.write_pattern_variable(node.keyword, node.ty, node.name);
            }
            Node::WildcardPattern(node) => {
                self.write_pattern_variable(node.keyword, node.ty, node.name);
            }
            Node::ListPattern(node) => self.write_collection(
                self.bracketed(node.left_bracket, node.elements, node.right_bracket),
                Collection {
                    type_arguments: node.type_arguments,
                    ..Collection::default()
                },
            ),
            Node::MapPattern(node) => self.write_collection(
                self.bracketed(node.left_bracket, node.elements, node.right_bracket),
                Collection {
                    type_arguments: node.type_arguments,
                    ..Collection::default()
                },
            ),
            Node::LogicalAndPattern(_) => {
                let indent = !self.style.is_3_7 || self.context != Context::Assignment;
                self.write_infix_chain(id, and_operands, indent);
            }
            Node::LogicalOrPattern(_) => {
                let indent = self.context != Context::SwitchExpressionCase
                    && (!self.style.is_3_7 || self.context != Context::Assignment);
                self.write_infix_chain(id, or_operands, indent);
            }
            Node::MapPatternEntry(node) => {
                self.write_assignment(node.key, node.separator, node.value);
            }
            Node::NullAssertPattern(node) => {
                self.visit(node.pattern);
                self.token(node.operator);
            }
            Node::NullCheckPattern(node) => {
                self.visit(node.pattern);
                self.token(node.operator);
            }
            Node::ObjectPattern(node) => self.write_object_pattern(node),
            Node::ParenthesizedPattern(node) => self.write_parenthesized(
                node.left_parenthesis,
                node.pattern,
                node.right_parenthesis,
            ),
            Node::PatternField(node) => {
                self.visit(node.name);
                self.visit(node.pattern);
            }
            Node::PatternFieldName(node) => {
                self.token(node.name);
                self.token(node.colon);
                if node.name.is_some() {
                    self.space();
                }
            }
            Node::RecordPattern(node) => self.write_record(
                self.bracketed(node.left_parenthesis, node.fields, node.right_parenthesis),
                None,
                false,
            ),
            Node::RelationalPattern(node) => {
                self.token(node.operator);
                self.space();
                self.visit(node.operand);
            }
            Node::RestPatternElement(node) => {
                self.write_prefix(Some(node.operator), node.pattern, false);
            }
            Node::WhenClause(node) => {
                self.write_prefix(Some(node.when_keyword), Some(node.expression), true);
            }
            _ => return false,
        }
        true
    }

    fn write_object_pattern(&mut self, node: &ObjectPattern) {
        let fields = self.list(node.fields);
        if !self.ast.can_split(fields, node.right_parenthesis) {
            self.visit(node.ty);
            self.token(node.left_parenthesis);
            self.token(node.right_parenthesis);
            return;
        }
        let mut builder = ListBuilder::new(ListStyle::DEFAULT);
        let bracket = self.build(|v| {
            v.visit(node.ty);
            v.token(node.left_parenthesis);
        });
        builder.add_left_bracket(bracket);
        builder.visit_all(self, fields);
        builder.right_bracket(self, node.right_parenthesis);
        let force_split = self
            .style
            .preserves_comma_before(self.ast, node.right_parenthesis);
        let piece = builder.build(self, force_split, true);
        self.add(piece);
    }

    fn write_statement(&mut self, node: &Node) -> bool {
        match node {
            Node::Block(node) => self.write_body(
                node.left_bracket,
                self.list(node.statements),
                node.right_bracket,
                false,
            ),
            Node::BlockFunctionBody(node) => self.write_block_function_body(node),
            Node::ExpressionFunctionBody(node) => self.write_expression_function_body(node),
            Node::NativeFunctionBody(node) => {
                self.space();
                self.token(node.native_keyword);
                self.visit_after_space(node.string_literal);
                self.token(node.semicolon);
            }
            Node::AssertStatement(node) => {
                self.token(node.assert_keyword);
                self.write_assertion(
                    node.left_parenthesis,
                    (node.condition, node.message),
                    node.right_parenthesis,
                );
                self.token(node.semicolon);
            }
            Node::AssertInitializer(node) => {
                self.token(node.assert_keyword);
                self.write_assertion(
                    node.left_parenthesis,
                    (node.condition, node.message),
                    node.right_parenthesis,
                );
            }
            Node::BreakStatement(node) => {
                self.token(node.break_keyword);
                self.visit_after_space(node.label);
                self.token(node.semicolon);
            }
            Node::ContinueStatement(node) => {
                self.token(node.continue_keyword);
                self.visit_after_space(node.label);
                self.token(node.semicolon);
            }
            Node::DoStatement(node) => {
                self.token(node.do_keyword);
                self.space();
                self.visit(node.body);
                self.space();
                self.write_control_flow_start(&Condition {
                    keyword: node.while_keyword,
                    left_parenthesis: node.left_parenthesis,
                    expression: node.condition,
                    case_clause: None,
                    right_parenthesis: node.right_parenthesis,
                });
                self.token(node.semicolon);
            }
            Node::ExpressionStatement(node) => {
                self.visit(node.expression);
                self.soft_token(node.semicolon);
            }
            Node::ForStatement(node) => self.write_for(&Loop {
                await_keyword: node.await_keyword,
                keyword: node.for_keyword,
                left_parenthesis: node.left_parenthesis,
                parts: node.for_loop_parts,
                right_parenthesis: node.right_parenthesis,
                body: node.body,
                has_block_body: matches!(self.ast.node(node.body), Node::Block(_)),
                force_split_body: false,
            }),
            Node::FunctionDeclarationStatement(node) => {
                let piece = self.node_piece(node.function_declaration);
                self.add(piece);
            }
            Node::IfStatement(node) => self.write_if_statement(node),
            Node::LabeledStatement(node) => {
                let mut sequence = SequenceBuilder::default();
                for &label in self.list(node.labels) {
                    sequence.visit(self, label);
                }
                sequence.visit(self, node.statement);
                let piece = sequence.build(self, false);
                self.add(piece);
            }
            Node::PatternVariableDeclarationStatement(node) => {
                self.visit(node.declaration);
                self.token(node.semicolon);
            }
            Node::PatternVariableDeclaration(node) => {
                let inline = self.context == Context::ForLoopVariable;
                self.with_metadata(node.metadata, inline, |v| {
                    v.token(node.keyword);
                    v.space();
                    v.write_assignment(node.pattern, node.equals, node.expression);
                });
            }
            Node::ReturnStatement(node) => {
                self.token(node.return_keyword);
                self.visit_after_space(node.expression);
                self.token(node.semicolon);
            }
            Node::SwitchStatement(node) => self.write_switch_statement(node),
            Node::TryStatement(node) => self.write_try(node),
            Node::VariableDeclarationStatement(node) => {
                self.visit(node.variables);
                self.token(node.semicolon);
            }
            Node::WhileStatement(node) => self.write_while(
                &Condition {
                    keyword: node.while_keyword,
                    left_parenthesis: node.left_parenthesis,
                    expression: node.condition,
                    case_clause: None,
                    right_parenthesis: node.right_parenthesis,
                },
                node.body,
            ),
            Node::YieldStatement(node) => {
                self.token(node.yield_keyword);
                self.token(node.star);
                self.space();
                self.visit(node.expression);
                self.token(node.semicolon);
            }
            _ => return false,
        }
        true
    }

    fn write_assertion(
        &mut self,
        left: TokenId,
        (condition, message): (NodeId, Option<NodeId>),
        right: TokenId,
    ) {
        let mut arguments = vec![condition];
        arguments.extend(message);
        self.write_arguments(Bracketed {
            left_bracket: left,
            elements: &arguments,
            right_bracket: right,
        });
    }

    fn write_declaration(&mut self, id: NodeId, node: &Node) -> bool {
        match node {
            Node::Annotation(node) => {
                self.token(node.at_sign);
                self.visit(node.name);
                self.visit(node.type_arguments);
                self.token(node.period);
                self.visit(node.constructor_name);
                self.visit(node.arguments);
            }
            Node::ClassDeclaration(node) => self.write_class_declaration(node),
            Node::ClassTypeAlias(node) => self.write_class_alias(node),
            Node::MixinDeclaration(node) => self.write_class(
                &TypeHeader {
                    metadata: node.metadata,
                    keywords: &[node.base_keyword, Some(node.mixin_keyword)],
                    name: Some(node.name),
                    type_parameters: node.type_parameters,
                    name_part: None,
                    clauses: &[node.on_clause, node.implements_clause],
                },
                node.body,
            ),
            Node::ExtensionDeclaration(node) => self.write_class(
                &TypeHeader {
                    metadata: node.metadata,
                    keywords: &[Some(node.extension_keyword)],
                    name: node.name,
                    type_parameters: node.type_parameters,
                    name_part: None,
                    clauses: &[node.on_clause],
                },
                node.body,
            ),
            Node::ExtensionTypeDeclaration(node) => self.write_class(
                &TypeHeader {
                    metadata: node.metadata,
                    keywords: &[Some(node.extension_keyword), Some(node.type_keyword)],
                    name: None,
                    type_parameters: None,
                    name_part: Some(node.name_part),
                    clauses: &[node.implements_clause],
                },
                node.body,
            ),
            Node::EnumDeclaration(node) => self.write_enum(
                &TypeHeader {
                    metadata: node.metadata,
                    keywords: &[Some(node.enum_keyword)],
                    name: None,
                    type_parameters: None,
                    name_part: Some(node.name_part),
                    clauses: &[node.with_clause, node.implements_clause],
                },
                node,
            ),
            Node::EnumConstantDeclaration(_) => {
                let piece = self.enum_constant(id, false, None);
                self.add(piece);
            }
            Node::ConstructorDeclaration(node) => self.write_constructor(node),
            Node::PrimaryConstructorBody(node) => self.write_primary_constructor_body(node),
            Node::ConstructorFieldInitializer(node) => {
                self.token(node.this_keyword);
                self.token(node.period);
                self.write_assignment(node.field_name, node.equals, node.expression);
            }
            Node::SuperConstructorInvocation(node) => {
                self.token(node.super_keyword);
                self.token(node.period);
                self.visit(node.constructor_name);
                self.visit(node.argument_list);
            }
            Node::RedirectingConstructorInvocation(node) => {
                self.token(node.this_keyword);
                self.token(node.period);
                self.visit(node.constructor_name);
                self.visit(node.argument_list);
            }
            Node::FieldDeclaration(node) => self.with_metadata(node.metadata, false, |v| {
                v.modifiers(&[
                    node.external_keyword,
                    node.static_keyword,
                    node.abstract_keyword,
                    node.covariant_keyword,
                ]);
                v.visit(node.fields);
                v.token(node.semicolon);
            }),
            Node::TopLevelVariableDeclaration(node) => {
                self.with_metadata(node.metadata, false, |v| {
                    v.modifier(node.external_keyword);
                    v.visit(node.variables);
                    v.token(node.semicolon);
                });
            }
            Node::VariableDeclarationList(node) => self.write_variables(node),
            Node::FunctionDeclaration(node) => {
                let Node::FunctionExpression(function) = *self.ast.node(node.function_expression)
                else {
                    return false;
                };
                self.write_function(
                    &Function {
                        metadata: node.metadata,
                        modifiers: [node.external_keyword, None],
                        return_type: node.return_type,
                        property_keyword: node.property_keyword,
                        name: Some(node.name),
                        type_parameters: function.type_parameters,
                        parameters: function.parameters,
                    },
                    function.body,
                );
            }
            Node::MethodDeclaration(node) => self.write_function(
                &Function {
                    metadata: node.metadata,
                    modifiers: [node.external_keyword, node.modifier_keyword],
                    return_type: node.return_type,
                    property_keyword: node.operator_keyword.or(node.property_keyword),
                    name: Some(node.name),
                    type_parameters: node.type_parameters,
                    parameters: node.parameters,
                },
                node.body,
            ),
            _ => return self.write_directive(node),
        }
        true
    }

    fn write_directive(&mut self, node: &Node) -> bool {
        match node {
            Node::LibraryDirective(node) => self.with_metadata(node.metadata, false, |v| {
                v.token(node.library_keyword);
                v.visit_after_space(node.name);
                v.token(node.semicolon);
            }),
            Node::ImportDirective(node) => self.write_import(&Import {
                metadata: node.metadata,
                keyword: node.import_keyword,
                uri: node.uri,
                configurations: node.configurations,
                deferred_keyword: node.deferred_keyword,
                as_keyword: node.as_keyword,
                prefix: node.prefix,
                combinators: node.combinators,
                semicolon: node.semicolon,
            }),
            Node::ExportDirective(node) => self.write_import(&Import {
                metadata: node.metadata,
                keyword: node.export_keyword,
                uri: node.uri,
                configurations: node.configurations,
                deferred_keyword: None,
                as_keyword: None,
                prefix: None,
                combinators: node.combinators,
                semicolon: node.semicolon,
            }),
            Node::PartDirective(node) => self.with_metadata(node.metadata, false, |v| {
                v.token(node.part_keyword);
                v.space();
                v.visit(node.uri);
                v.token(node.semicolon);
            }),
            Node::PartOfDirective(node) => self.with_metadata(node.metadata, false, |v| {
                v.token(node.part_keyword);
                v.space();
                v.token(node.of_keyword);
                v.space();
                v.visit(node.library_name);
                v.visit(node.uri);
                v.token(node.semicolon);
            }),
            Node::Configuration(node) => self.write_configuration(node),
            Node::FunctionTypeAlias(node) => self.with_metadata(node.metadata, false, |v| {
                v.token(node.typedef_keyword);
                v.space();
                if node.return_type.is_some() {
                    v.visit(node.return_type);
                    v.space();
                }
                v.token(node.name);
                v.visit(node.type_parameters);
                v.visit(node.parameters);
                v.token(node.semicolon);
            }),
            Node::GenericTypeAlias(node) => self.with_metadata(node.metadata, false, |v| {
                v.token(node.typedef_keyword);
                v.space();
                v.token(node.name);
                v.visit(node.type_parameters);
                v.space();
                let equals = v.token_piece(node.equals);
                let ty = v.node_piece(node.ty);
                let piece = if v.style.is_3_7 {
                    v.old_assign_piece(None, equals, ty, false)
                } else {
                    v.assign_piece(equals, ty)
                };
                v.add(piece);
                v.token(node.semicolon);
            }),
            _ => return false,
        }
        true
    }

    fn write_configuration(&mut self, node: &Configuration) {
        self.token(node.if_keyword);
        self.space();
        self.token(node.left_parenthesis);
        if let (Some(equals), Some(value)) = (node.equal_token, node.value) {
            self.hoist_leading_comments(self.ast.begin(node.name), |v| {
                let name = v.build(|v| {
                    v.visit(node.name);
                    v.space();
                    v.token(equals);
                });
                let value = v.node_piece(value);
                v.infix_piece(&[name, value], Indent::Expression)
            });
        } else {
            self.visit(node.name);
        }
        self.token(node.right_parenthesis);
        self.space();
        self.visit(node.uri);
    }

    fn write_class_declaration(&mut self, node: &ClassDeclaration) {
        self.write_class(
            &TypeHeader {
                metadata: node.metadata,
                keywords: &[
                    node.abstract_keyword,
                    node.base_keyword,
                    node.interface_keyword,
                    node.final_keyword,
                    node.sealed_keyword,
                    node.mixin_keyword,
                    Some(node.class_keyword),
                ],
                name: None,
                type_parameters: None,
                name_part: Some(node.name_part),
                clauses: &[
                    node.extends_clause,
                    node.with_clause,
                    node.implements_clause,
                    node.native_clause,
                ],
            },
            node.body,
        );
    }

    fn write_class_alias(&mut self, node: &ClassTypeAlias) {
        self.write_mixin_application(
            &TypeHeader {
                metadata: node.metadata,
                keywords: &[
                    node.abstract_keyword,
                    node.base_keyword,
                    node.interface_keyword,
                    node.final_keyword,
                    node.sealed_keyword,
                    node.mixin_keyword,
                    Some(node.typedef_keyword),
                ],
                name: Some(node.name),
                type_parameters: node.type_parameters,
                name_part: None,
                clauses: &[Some(node.with_clause), node.implements_clause],
            },
            &Application {
                equals: node.equals,
                superclass: node.superclass,
                semicolon: node.semicolon,
            },
        );
    }

    fn write_constructor(&mut self, node: &ConstructorDeclaration) {
        let Node::FormalParameterList(list) = *self.ast.node(node.parameters) else {
            self.fail("unexpected parameter list");
            return;
        };
        self.with_metadata(node.metadata, false, |v| {
            let header = v.build(|v| {
                v.modifier(node.external_keyword);
                v.modifier(node.const_keyword);
                if node.type_name.is_some() || node.name.is_some() {
                    v.modifier(node.new_keyword);
                    v.modifier(node.factory_keyword);
                    v.visit(node.type_name);
                } else {
                    v.token(node.new_keyword);
                    v.token(node.factory_keyword);
                }
                v.token(node.period);
                v.token(node.name);
            });
            let parameters = v.node_piece(node.parameters);
            let mut redirect = None;
            let mut initializer_separator = None;
            let mut initializers = None;
            if let Some(constructor) = node.redirected_constructor {
                let separator = v.build(|v| {
                    v.token(node.separator);
                    v.space();
                });
                redirect = Some(if v.style.is_3_7 {
                    let constructor = v.node_piece_in(constructor, Context::Assignment);
                    v.old_assign_piece(None, separator, constructor, false)
                } else {
                    let constructor = v.node_piece(constructor);
                    v.assign_piece(separator, constructor)
                });
            } else if !node.initializers.is_empty() {
                initializer_separator = node.separator.map(|separator| v.token_piece(separator));
                initializers = Some(v.comma_separated(node.initializers));
            }
            let body = v.node_piece(node.body);
            v.add_piece(Kind::Constructor(Box::new(Constructor {
                header,
                parameters: Some(parameters),
                redirect,
                initializer_separator,
                initializers,
                body,
                can_split_parameters: v
                    .ast
                    .can_split(v.list(list.parameters), list.right_parenthesis),
                has_optional_parameter: list.right_delimiter.is_some(),
            })));
        });
    }

    fn write_primary_constructor_body(&mut self, node: &PrimaryConstructorBody) {
        self.with_metadata(node.metadata, false, |v| {
            let header = v.build(|v| v.token(node.this_keyword));
            let mut initializer_separator = None;
            let mut initializers = None;
            if !node.initializers.is_empty() {
                initializer_separator = node.colon.map(|colon| v.token_piece(colon));
                initializers = Some(v.comma_separated(node.initializers));
            }
            let body = v.node_piece(node.body);
            v.add_piece(Kind::Constructor(Box::new(Constructor {
                header,
                parameters: None,
                redirect: None,
                initializer_separator,
                initializers,
                body,
                can_split_parameters: false,
                has_optional_parameter: false,
            })));
        });
    }

    fn write_variables(&mut self, node: &VariableDeclarationList) {
        let inline = self.context == Context::ForLoopVariable;
        self.with_metadata(node.metadata, inline, |v| {
            let header = v.build(|v| {
                v.modifier(node.late_keyword);
                v.modifier(node.keyword);
                v.visit(node.ty);
            });
            let mut variables = Vec::new();
            for &variable in v.list(node.variables) {
                let Node::VariableDeclaration(variable) = *v.ast.node(variable) else {
                    v.fail("unexpected variable");
                    return;
                };
                variables.push(match (variable.equals, variable.initializer) {
                    (Some(equals), Some(initializer)) => {
                        v.initialized_variable(variable.name, equals, initializer)
                    }
                    _ => v.token_piece_with_comma(variable.name),
                });
            }
            let piece = v.variable_piece(header, &variables, node.ty.is_some());
            v.add(piece);
        });
    }

    fn initialized_variable(
        &mut self,
        name: TokenId,
        equals: TokenId,
        initializer: NodeId,
    ) -> PieceId {
        if self.style.is_3_7 {
            let name = self.token_piece(name);
            let equals = self.build(|v| {
                v.space();
                v.token(equals);
            });
            let value = self.node_piece_with_comma(initializer, Context::Assignment);
            let can_block_split = self.ast.can_block_split(initializer);
            self.old_assign_piece(Some(name), equals, value, can_block_split)
        } else {
            let name = self.build(|v| {
                v.token(name);
                v.space();
                v.token(equals);
            });
            let value = self.node_piece_with_comma(initializer, Context::None);
            self.assign_piece(name, value)
        }
    }

    fn write_type_node(&mut self, node: &Node) -> bool {
        match node {
            Node::DeclaredIdentifier(node) => self.write_parameter(&Parameter {
                metadata: node.metadata,
                modifiers: [node.keyword, None, None],
                ty: node.ty,
                name: Some(node.name),
                ..Parameter::default()
            }),
            Node::FormalParameterList(node) => self.write_formal_parameters(node),
            Node::RegularFormalParameter(node) => self.write_formal_parameter(
                &Parameter {
                    metadata: node.metadata,
                    modifiers: [
                        node.required_keyword,
                        node.covariant_keyword,
                        node.const_final_or_var_keyword,
                    ],
                    ty: node.ty,
                    field_keyword: None,
                    period: None,
                    name: node.name,
                    default_clause: node.default_clause,
                },
                node.function_typed_suffix,
            ),
            Node::FieldFormalParameter(node) => self.write_formal_parameter(
                &Parameter {
                    metadata: node.metadata,
                    modifiers: [
                        node.required_keyword,
                        node.covariant_keyword,
                        node.const_final_or_var_keyword,
                    ],
                    ty: node.ty,
                    field_keyword: Some(node.this_keyword),
                    period: Some(node.period),
                    name: Some(node.name),
                    default_clause: node.default_clause,
                },
                node.function_typed_suffix,
            ),
            Node::SuperFormalParameter(node) => self.write_formal_parameter(
                &Parameter {
                    metadata: node.metadata,
                    modifiers: [
                        node.required_keyword,
                        node.covariant_keyword,
                        node.const_final_or_var_keyword,
                    ],
                    ty: node.ty,
                    field_keyword: Some(node.super_keyword),
                    period: Some(node.period),
                    name: Some(node.name),
                    default_clause: node.default_clause,
                },
                node.function_typed_suffix,
            ),
            Node::GenericFunctionType(node) => self.write_function_type(
                &Parameter {
                    ty: node.return_type,
                    name: Some(node.function_keyword),
                    ..Parameter::default()
                },
                FunctionType {
                    type_parameters: node.type_parameters,
                    parameters: node.parameters,
                    question: node.question,
                },
            ),
            Node::RecordTypeAnnotation(node) => self.write_record_type(node),
            Node::RecordTypeAnnotationNamedField(node) => self.write_parameter(&Parameter {
                metadata: node.metadata,
                ty: Some(node.ty),
                name: Some(node.name),
                ..Parameter::default()
            }),
            Node::RecordTypeAnnotationPositionalField(node) => self.write_parameter(&Parameter {
                metadata: node.metadata,
                ty: Some(node.ty),
                name: node.name,
                ..Parameter::default()
            }),
            Node::TypeArgumentList(node) => self.write_type_list(self.bracketed(
                node.left_bracket,
                node.arguments,
                node.right_bracket,
            )),
            Node::TypeParameterList(node) => self.write_type_list(self.bracketed(
                node.left_bracket,
                node.type_parameters,
                node.right_bracket,
            )),
            Node::TypeParameter(node) => self.write_type_parameter(node),
            _ => return false,
        }
        true
    }

    fn write_type_parameter(&mut self, node: &TypeParameter) {
        self.with_metadata(node.metadata, true, |v| {
            let Some(bound) = node.bound else {
                v.token(node.name);
                return;
            };
            let parameter = v.build(|v| v.token(node.name));
            let bound = v.build(|v| {
                v.token(node.extends_keyword);
                v.space();
                v.visit(bound);
            });
            v.add_piece(Kind::TypeParameterBound { parameter, bound });
        });
    }

    fn write_formal_parameters(&mut self, node: &FormalParameterList) {
        let parameters = self.list(node.parameters);
        if !self.ast.can_split(parameters, node.right_parenthesis) {
            self.soft_token(node.left_parenthesis);
            self.soft_token(node.right_parenthesis);
            return;
        }
        let first_optional = node.left_delimiter.and_then(|delimiter| {
            let offset = self.ast.token(delimiter).offset;
            parameters
                .iter()
                .position(|&parameter| self.ast.offset(parameter) > offset)
        });
        let is_representation = !self.style.is_3_13_or_later
            && self
                .ast
                .parent(parameters.first().copied().unwrap_or(self.ast.root))
                .and_then(|list| self.ast.parent(list))
                .and_then(|name| self.ast.parent(name))
                .is_some_and(|ty| matches!(self.ast.node(ty), Node::ExtensionTypeDeclaration(_)));
        let mut builder = ListBuilder::new(if is_representation {
            ListStyle::commas(Commas::NonTrailing)
        } else {
            ListStyle::DEFAULT
        });
        let bracket = self.build(|v| {
            v.token(node.left_parenthesis);
            if first_optional == Some(0) {
                v.token(node.left_delimiter);
            }
        });
        builder.add_left_bracket(bracket);
        for (index, &parameter) in parameters.iter().enumerate() {
            if index > 0
                && first_optional == Some(index)
                && let Some(delimiter) = node.left_delimiter
            {
                builder.left_delimiter(self, delimiter);
            }
            builder.visit(self, parameter);
        }
        builder.right_bracket_after_delimiter(self, node.right_parenthesis, node.right_delimiter);
        let last = node.right_delimiter.unwrap_or(node.right_parenthesis);
        let force_split = self.style.preserves_comma_before(self.ast, last);
        let piece = builder.build(self, force_split, self.style.is_3_13_or_later);
        self.add(piece);
    }

    fn write_record_type(&mut self, node: &RecordTypeAnnotation) {
        let positional = self.list(node.positional_fields);
        let named = node
            .named_fields
            .and_then(|fields| match self.ast.node(fields) {
                Node::RecordTypeAnnotationNamedFields(fields) => Some(*fields),
                _ => None,
            });
        let is_single_positional = positional.len() == 1 && named.is_none();
        let mut builder = ListBuilder::new(ListStyle::commas(if is_single_positional {
            Commas::AlwaysTrailing
        } else {
            Commas::Trailing
        }));
        let bracket = self.build(|v| {
            v.token(node.left_parenthesis);
            if positional.is_empty()
                && let Some(named) = named
            {
                v.token(named.left_bracket);
            }
        });
        builder.add_left_bracket(bracket);
        builder.visit_all(self, positional);
        if let Some(named) = named {
            if !positional.is_empty() {
                builder.left_delimiter(self, named.left_bracket);
            }
            builder.visit_all(self, self.list(named.fields));
        }
        let right_delimiter = named.map(|named| named.right_bracket);
        builder.right_bracket_after_delimiter(self, node.right_parenthesis, right_delimiter);
        let last = right_delimiter.unwrap_or(node.right_parenthesis);
        let force_split =
            !is_single_positional && self.style.preserves_comma_before(self.ast, last);
        let piece = builder.build(self, force_split, true);
        self.add(piece);
        self.token(node.question);
    }
}
