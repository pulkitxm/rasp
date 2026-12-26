use crate::ast::{
    BlockFunctionBody, CaseClause, EnumConstantDeclaration, ExpressionFunctionBody,
    IndexExpression, Node, NodeId, NodeList, TryStatement,
};
use crate::ext::BlockFormat;
use crate::token::{TokenId, TokenKind};

use super::list_builder::ListBuilder;
use super::piece::{Commas, IfCase, Kind, ListStyle, OldAssign, PieceId, Variable};
use super::sequence_builder::SequenceBuilder;
use super::state::{Indent, SPLIT};
use super::writer::{Context, Visitor};

#[derive(Clone, Copy)]
pub(super) struct Bracketed<'a> {
    pub left_bracket: TokenId,
    pub elements: &'a [NodeId],
    pub right_bracket: TokenId,
}

#[derive(Clone, Copy)]
pub(super) struct ListOptions {
    pub style: ListStyle,
    pub preserve_newlines: bool,
    pub allow_block_argument: bool,
    pub block_shaped: bool,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self {
            style: ListStyle::DEFAULT,
            preserve_newlines: false,
            allow_block_argument: false,
            block_shaped: true,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Collection {
    pub const_keyword: Option<TokenId>,
    pub type_arguments: Option<NodeId>,
    pub options: ListOptions,
    pub split_eagerly: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Function {
    pub metadata: NodeList,
    pub modifiers: [Option<TokenId>; 2],
    pub return_type: Option<NodeId>,
    pub property_keyword: Option<TokenId>,
    pub name: Option<TokenId>,
    pub type_parameters: Option<NodeId>,
    pub parameters: Option<NodeId>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Parameter {
    pub metadata: NodeList,
    pub modifiers: [Option<TokenId>; 3],
    pub ty: Option<NodeId>,
    pub field_keyword: Option<TokenId>,
    pub period: Option<TokenId>,
    pub name: Option<TokenId>,
    pub default_clause: Option<NodeId>,
}

#[derive(Clone, Copy)]
pub(super) struct FunctionType {
    pub type_parameters: Option<NodeId>,
    pub parameters: NodeId,
    pub question: Option<TokenId>,
}

#[derive(Clone, Copy)]
pub(super) struct Condition {
    pub keyword: TokenId,
    pub left_parenthesis: TokenId,
    pub expression: NodeId,
    pub case_clause: Option<NodeId>,
    pub right_parenthesis: TokenId,
}

#[derive(Clone, Copy)]
pub(super) struct Import {
    pub metadata: NodeList,
    pub keyword: TokenId,
    pub uri: NodeId,
    pub configurations: NodeList,
    pub deferred_keyword: Option<TokenId>,
    pub as_keyword: Option<TokenId>,
    pub prefix: Option<NodeId>,
    pub combinators: NodeList,
    pub semicolon: TokenId,
}

#[derive(Clone, Copy)]
pub(super) struct Assignment {
    pub operator: TokenId,
    pub right: NodeId,
    pub right_context: Context,
}

pub(super) type Operation = (NodeId, TokenId, NodeId);

struct InfixChain {
    destructure: fn(&Node) -> Option<Operation>,
    precedence: u8,
    operands: Vec<PieceId>,
}

fn precedence(kind: TokenKind) -> u8 {
    match kind {
        TokenKind::QuestionQuestion => 4,
        TokenKind::BarBar => 5,
        TokenKind::AmpAmp => 6,
        TokenKind::EqEq | TokenKind::BangEq => 7,
        TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq => 8,
        TokenKind::Bar => 9,
        TokenKind::Caret => 10,
        TokenKind::Amp => 11,
        TokenKind::LtLt | TokenKind::GtGt | TokenKind::GtGtGt => 12,
        TokenKind::Plus | TokenKind::Minus => 13,
        TokenKind::Star | TokenKind::Slash | TokenKind::TildeSlash | TokenKind::Percent => 14,
        _ => 0,
    }
}

impl<'a> Visitor<'a> {
    pub fn infix_piece(&mut self, operands: &[PieceId], indent: Indent) -> PieceId {
        let operands = self.pieces.slice(operands);
        self.pieces.add(Kind::Infix {
            operands,
            indent,
            conditional: false,
            is_3_7: self.style.is_3_7,
        })
    }

    pub fn conditional_piece(&mut self, operands: &[PieceId]) -> PieceId {
        let is_3_7 = self.style.is_3_7;
        let operands = self.pieces.slice(operands);
        self.pieces.add(Kind::Infix {
            operands,
            indent: if is_3_7 {
                Indent::Expression
            } else {
                Indent::Infix
            },
            conditional: true,
            is_3_7,
        })
    }

    pub fn assign_piece(&mut self, left: PieceId, right: PieceId) -> PieceId {
        self.pieces.add(Kind::Assign {
            left,
            right,
            avoid_split: true,
        })
    }

    pub fn old_assign_piece(
        &mut self,
        left: Option<PieceId>,
        operator: PieceId,
        right: PieceId,
        can_block_split_right: bool,
    ) -> PieceId {
        self.pieces.add(Kind::OldAssign(OldAssign {
            left,
            operator,
            right,
            can_block_split_left: false,
            can_block_split_right,
            avoid_block_split_right: false,
        }))
    }

    pub fn variable_piece(
        &mut self,
        header: PieceId,
        variables: &[PieceId],
        has_type: bool,
    ) -> PieceId {
        let variables = self.pieces.slice(variables);
        self.pieces.add(Kind::Variable(Variable {
            header,
            variables,
            has_type,
            is_3_7: self.style.is_3_7,
        }))
    }

    pub fn write_argument_list(&mut self, list: NodeId) {
        let (left_bracket, elements, right_bracket) = self.ast.argument_list(list);
        self.write_arguments(Bracketed {
            left_bracket,
            elements,
            right_bracket,
        });
    }

    pub fn write_arguments(&mut self, list: Bracketed<'_>) {
        if self.style.is_3_7 {
            self.write_list(
                list,
                ListOptions {
                    allow_block_argument: true,
                    ..ListOptions::default()
                },
            );
            return;
        }
        if !self.ast.can_split(list.elements, list.right_bracket) {
            self.token(list.left_bracket);
            self.token(list.right_bracket);
            return;
        }
        self.contents.begin_call(self.ast, list.elements);
        let mut builder = ListBuilder::new(ListStyle::DEFAULT);
        builder.left_bracket(self, list.left_bracket);
        builder.visit_all(self, list.elements);
        builder.set_block_argument(self.ast, list.elements);
        builder.right_bracket(self, list.right_bracket);
        let force_split = self
            .style
            .preserves_comma_before(self.ast, list.right_bracket);
        let piece = builder.build(self, force_split, true);
        if self.contents.end_call() && !self.pieces.has_block_element(piece) {
            self.pieces.pin(piece, SPLIT);
        }
        self.add(piece);
    }

    pub fn write_body(
        &mut self,
        left_bracket: TokenId,
        contents: &'a [NodeId],
        right_bracket: TokenId,
        force_split: bool,
    ) {
        if !force_split && !self.ast.can_split(contents, right_bracket) {
            self.token(left_bracket);
            self.token(right_bracket);
            return;
        }
        let mut sequence = SequenceBuilder::default();
        sequence.soft_left_bracket(self, left_bracket);
        let mut needs_blank = false;
        for &node in contents {
            sequence.visit_spaced(self, node, needs_blank);
            needs_blank = self.ast.has_non_empty_body(node);
        }
        sequence.right_bracket(self, right_bracket);
        let piece = sequence.build(self, force_split);
        self.add(piece);
    }

    pub fn write_block(&mut self, block: NodeId, force_split: bool) {
        if let Node::Block(block) = *self.ast.node(block) {
            self.write_body(
                block.left_bracket,
                self.list(block.statements),
                block.right_bracket,
                force_split,
            );
        } else {
            self.visit(block);
        }
    }

    pub fn write_collection(&mut self, list: Bracketed<'_>, collection: Collection) {
        self.modifier(collection.const_keyword);
        self.visit(collection.type_arguments);
        if !self.ast.can_split(list.elements, list.right_bracket) {
            self.token(list.left_bracket);
            self.token(list.right_bracket);
            return;
        }
        if collection.split_eagerly {
            self.contents
                .begin_collection(self.context == Context::NamedExpression);
        }
        let piece = self.build(|v| v.write_list(list, collection.options));
        if collection.split_eagerly && self.contents.end_collection(list.elements.len()) {
            self.pieces.pin(piece, SPLIT);
        }
        self.add(piece);
    }

    pub fn comma_separated(&mut self, nodes: NodeList) -> PieceId {
        let mut builder = ListBuilder::new(ListStyle::commas(Commas::NonTrailing));
        builder.visit_all(self, self.list(nodes));
        builder.build(self, false, true)
    }

    pub fn write_control_flow_start(&mut self, condition: &Condition) {
        self.token(condition.keyword);
        self.space();
        self.token(condition.left_parenthesis);
        self.visit(condition.expression);
        self.token(condition.right_parenthesis);
    }

    pub fn enum_constant(
        &mut self,
        node: NodeId,
        comma_after: bool,
        semicolon: Option<TokenId>,
    ) -> PieceId {
        let Node::EnumConstantDeclaration(EnumConstantDeclaration {
            metadata,
            name,
            arguments,
            ..
        }) = *self.ast.node(node)
        else {
            self.fail("unexpected enum constant");
            return self.node_piece(node);
        };
        self.build_with_metadata(metadata, false, |v| {
            v.token(name);
            if let Some(arguments) = arguments
                && let Node::EnumConstantArguments(arguments) = *v.ast.node(arguments)
            {
                v.visit(arguments.type_arguments);
                v.visit(arguments.constructor_selector);
                v.visit(arguments.argument_list);
            }
            let comma = v.ast.comma_after(node);
            if comma_after {
                v.token(comma);
            } else if let Some(semicolon) = semicolon {
                let piece = v.token_piece_after(semicolon, comma);
                v.add(piece);
            }
        })
    }

    pub fn write_function(&mut self, function: &Function, body: NodeId) {
        self.with_metadata(function.metadata, false, |v| {
            v.write_function_and_return_type(&function.modifiers, function.return_type, |v| {
                if function.return_type.is_none() {
                    v.modifiers(&function.modifiers);
                }
                v.modifier(function.property_keyword);
                v.token(function.name);
                v.visit(function.type_parameters);
                v.visit(function.parameters);
                v.visit(body);
            });
        });
    }

    fn write_function_and_return_type(
        &mut self,
        modifiers: &[Option<TokenId>],
        return_type: Option<NodeId>,
        write_function: impl FnOnce(&mut Self),
    ) {
        let Some(return_type) = return_type else {
            write_function(self);
            return;
        };
        let first_token = modifiers
            .iter()
            .flatten()
            .next()
            .copied()
            .unwrap_or_else(|| self.ast.begin(return_type));
        self.hoist_leading_comments(first_token, |v| {
            let return_type = v.build(|v| {
                v.modifiers(modifiers);
                v.visit(return_type);
            });
            let signature = v.build(write_function);
            v.variable_piece(return_type, &[signature], true)
        });
    }

    fn write_default_value(&mut self, parameter: PieceId, default_clause: Option<NodeId>) {
        let clause = default_clause.map(|clause| self.ast.node(clause));
        let Some(Node::FormalParameterDefaultClause(clause)) = clause else {
            self.add(parameter);
            return;
        };
        let is_3_7 = self.style.is_3_7;
        let is_equals = self.ast.kind(clause.separator) == TokenKind::Eq;
        let operator = self.build(|v| {
            if !is_3_7 {
                v.add(parameter);
            }
            if is_equals {
                v.space();
            }
            v.token(clause.separator);
            if !is_equals {
                v.space();
            }
        });
        let value = self.node_piece_in(clause.value, Context::Assignment);
        let piece = if is_3_7 {
            let can_block_split = self.ast.can_block_split(clause.value);
            self.old_assign_piece(Some(parameter), operator, value, can_block_split)
        } else {
            self.assign_piece(operator, value)
        };
        self.add(piece);
    }

    pub fn write_function_type(&mut self, parameter: &Parameter, function: FunctionType) {
        self.with_metadata(parameter.metadata, true, |v| {
            let modifiers = &parameter.modifiers;
            let write = |v: &mut Self| {
                if parameter.ty.is_none() {
                    v.modifiers(modifiers);
                }
                v.token(parameter.field_keyword);
                v.token(parameter.period);
                v.token(parameter.name);
                v.visit(function.type_parameters);
                v.visit(function.parameters);
                v.token(function.question);
            };
            if parameter.default_clause.is_some() {
                let piece =
                    v.build(|v| v.write_function_and_return_type(modifiers, parameter.ty, write));
                v.write_default_value(piece, parameter.default_clause);
            } else {
                v.write_function_and_return_type(modifiers, parameter.ty, write);
            }
        });
    }

    pub fn write_formal_parameter(&mut self, parameter: &Parameter, suffix: Option<NodeId>) {
        let suffix = suffix.map(|suffix| self.ast.node(suffix));
        if let Some(Node::FunctionTypedFormalParameterSuffix(suffix)) = suffix {
            self.write_function_type(
                parameter,
                FunctionType {
                    type_parameters: suffix.type_parameters,
                    parameters: suffix.formal_parameters,
                    question: suffix.question,
                },
            );
        } else {
            self.write_parameter(parameter);
        }
    }

    pub fn write_parameter(&mut self, parameter: &Parameter) {
        self.with_metadata(parameter.metadata, true, |v| {
            let ty = parameter.ty.map(|ty| {
                v.build(|v| {
                    v.modifiers(&parameter.modifiers);
                    v.visit(ty);
                })
            });
            let name = parameter.name.map(|name| {
                v.build(|v| {
                    if ty.is_none() {
                        v.modifiers(&parameter.modifiers);
                    }
                    v.token(parameter.field_keyword);
                    v.token(parameter.period);
                    v.token(name);
                })
            });
            let piece = match (ty, name) {
                (Some(ty), Some(name)) => v.variable_piece(ty, &[name], true),
                (Some(piece), None) | (None, Some(piece)) => piece,
                (None, None) => {
                    v.fail("a parameter without type and name");
                    return;
                }
            };
            v.write_default_value(piece, parameter.default_clause);
        });
    }

    pub fn write_parenthesized(&mut self, left: TokenId, content: NodeId, right: TokenId) {
        self.token(left);
        self.visit(content);
        self.token(right);
    }

    pub fn write_if_condition(&mut self, condition: &Condition) {
        let clause = condition.case_clause.map(|clause| *self.ast.node(clause));
        let Some(Node::CaseClause(CaseClause {
            case_keyword,
            guarded_pattern,
        })) = clause
        else {
            self.write_control_flow_start(condition);
            return;
        };
        self.token(condition.keyword);
        self.space();
        self.token(condition.left_parenthesis);
        let (pattern, when_clause) = self.guarded_pattern(guarded_pattern);
        let value = self.node_piece(condition.expression);
        let case = self.build(|v| {
            v.token(case_keyword);
            v.space();
            v.visit(pattern);
        });
        let guard = when_clause.map(|clause| self.node_piece(clause));
        self.add_piece(Kind::IfCase(IfCase {
            value,
            pattern: case,
            guard,
            can_block_split_pattern: self.ast.can_block_split(pattern),
            block_format_with_guard: !self.style.is_3_13_or_later,
        }));
        self.token(condition.right_parenthesis);
    }

    pub fn guarded_pattern(&self, node: NodeId) -> (NodeId, Option<NodeId>) {
        match self.ast.node(node) {
            Node::GuardedPattern(guarded) => (guarded.pattern, guarded.when_clause),
            _ => (node, None),
        }
    }

    pub fn write_try(&mut self, node: &TryStatement) {
        self.token(node.try_keyword);
        self.space();
        self.write_block(node.body, false);
        let clauses = self.list(node.catch_clauses);
        for (index, &clause) in clauses.iter().enumerate() {
            let Node::CatchClause(clause) = *self.ast.node(clause) else {
                self.fail("unexpected catch clause");
                return;
            };
            self.space();
            if clause.on_keyword.is_some() {
                self.modifier(clause.on_keyword);
                self.visit(clause.exception_type);
            }
            if clause.on_keyword.is_some() && clause.catch_keyword.is_some() {
                self.space();
            }
            if let (Some(keyword), Some(left), Some(right)) = (
                clause.catch_keyword,
                clause.left_parenthesis,
                clause.right_parenthesis,
            ) {
                self.token(keyword);
                self.space();
                let mut parameters = ListBuilder::new(ListStyle::commas(Commas::NonTrailing));
                parameters.left_bracket(self, left);
                for parameter in [clause.exception_parameter, clause.stack_trace_parameter]
                    .into_iter()
                    .flatten()
                {
                    parameters.visit(self, parameter);
                }
                parameters.right_bracket(self, right);
                let piece = parameters.build(self, false, true);
                self.add(piece);
            }
            self.space();
            let force_split = index + 1 < clauses.len() || node.finally_block.is_some();
            self.write_block(clause.body, force_split);
        }
        if let Some(block) = node.finally_block {
            self.space();
            self.token(node.finally_keyword);
            self.space();
            self.write_block(block, false);
        }
    }

    pub fn write_import(&mut self, import: &Import) {
        self.with_metadata(import.metadata, false, |v| {
            let directive = v.build(|v| {
                v.token(import.keyword);
                v.space();
                v.visit(import.uri);
            });
            let mut clauses = Vec::new();
            for &configuration in v.list(import.configurations) {
                clauses.push(v.node_piece(configuration));
            }
            if import.as_keyword.is_some() {
                clauses.push(v.build(|v| {
                    v.modifier(import.deferred_keyword);
                    v.token(import.as_keyword);
                    v.space();
                    v.visit(import.prefix);
                }));
            }
            for &combinator in v.list(import.combinators) {
                let (keyword, names) = match v.ast.node(combinator) {
                    Node::HideCombinator(node) => (node.keyword, node.names),
                    Node::ShowCombinator(node) => (node.keyword, node.names),
                    _ => continue,
                };
                let mut operands = vec![v.token_piece(keyword)];
                for &name in v.list(names) {
                    operands.push(v.token_piece_with_comma(v.ast.begin(name)));
                }
                clauses.push(v.infix_piece(&operands, Indent::Expression));
            }
            if clauses.is_empty() {
                v.add(directive);
            } else {
                let clauses = v.pieces.slice(&clauses);
                v.add_piece(Kind::Clause {
                    header: directive,
                    clauses,
                    allow_leading: false,
                });
            }
            v.token(import.semicolon);
        });
    }

    pub fn write_index_expression(&mut self, index: &IndexExpression) {
        self.token(index.question);
        self.token(index.period);
        if self.style.is_3_7 {
            self.write_parenthesized(index.left_bracket, index.index, index.right_bracket);
            return;
        }
        let content = self.build(|v| {
            v.write_parenthesized(index.left_bracket, index.index, index.right_bracket);
        });
        self.add_piece(Kind::Grouping(content));
    }

    pub fn write_infix(
        &mut self,
        left: NodeId,
        operators: [Option<TokenId>; 2],
        right: NodeId,
        indent: Indent,
    ) {
        let left = self.build(|v| v.visit(left));
        let right = self.build(|v| {
            v.token(operators[0]);
            v.token(operators[1]);
            v.space();
            v.visit(right);
        });
        let piece = self.infix_piece(&[left, right], indent);
        self.add(piece);
    }

    pub fn write_infix_chain(
        &mut self,
        node: NodeId,
        destructure: fn(&Node) -> Option<Operation>,
        indent: bool,
    ) {
        let precedence = destructure(self.ast.node(node))
            .map_or(0, |(_, operator, _)| precedence(self.ast.kind(operator)));
        let mut chain = InfixChain {
            destructure,
            precedence,
            operands: Vec::new(),
        };
        let last = self.build(|v| v.write_infix_operands(node, &mut chain));
        chain.operands.push(last);
        let indent = if indent { Indent::Infix } else { Indent::None };
        let piece = self.infix_piece(&chain.operands, indent);
        self.add(piece);
    }

    fn write_infix_operands(&mut self, node: NodeId, chain: &mut InfixChain) {
        match (chain.destructure)(self.ast.node(node)) {
            Some((left, operator, right))
                if precedence(self.ast.kind(operator)) == chain.precedence =>
            {
                let piece = self.build(|v| {
                    v.write_infix_operands(left, chain);
                    v.space();
                    v.token(operator);
                });
                chain.operands.push(piece);
                self.write_infix_operands(right, chain);
            }
            _ => self.visit(node),
        }
    }

    pub fn write_list(&mut self, list: Bracketed<'_>, options: ListOptions) {
        if !self.ast.can_split(list.elements, list.right_bracket) {
            self.token(list.left_bracket);
            self.token(list.right_bracket);
            return;
        }
        let mut builder = ListBuilder::new(options.style);
        builder.left_bracket(self, list.left_bracket);
        if options.preserve_newlines
            && self
                .ast
                .contains_line_comments(list.elements, list.right_bracket)
        {
            self.preserve_newlines(list.elements, &mut builder);
        } else {
            builder.visit_all(self, list.elements);
            if options.allow_block_argument {
                builder.set_block_argument(self.ast, list.elements);
            }
        }
        builder.right_bracket(self, list.right_bracket);
        let force_split = options.style.commas != Commas::AlwaysTrailing
            && self
                .style
                .preserves_comma_before(self.ast, list.right_bracket);
        let piece = builder.build(self, force_split, options.block_shaped);
        self.add(piece);
    }

    fn preserve_newlines(&mut self, elements: &[NodeId], builder: &mut ListBuilder<'a>) {
        let style = ListStyle::commas(Commas::NonTrailing);
        let mut line = ListBuilder::new(style);
        let mut previous: Option<NodeId> = None;
        for &element in elements {
            let begin = self.ast.begin(element);
            let starts_line = previous.is_none_or(|previous| {
                self.comments
                    .has_newline_between(self.ast.end(previous), begin)
            });
            if starts_line {
                if previous.is_some() {
                    let finished = std::mem::replace(&mut line, ListBuilder::new(style));
                    builder.add_inner_builder(self, finished, false);
                }
                builder.add_comments_before(self, begin);
            }
            line.visit(self, element);
            previous = Some(element);
        }
        if previous.is_some() {
            builder.add_inner_builder(self, line, false);
        }
    }

    pub fn write_pattern_variable(
        &mut self,
        keyword: Option<TokenId>,
        ty: Option<NodeId>,
        name: TokenId,
    ) {
        if keyword.is_none() && ty.is_none() {
            self.token(name);
            return;
        }
        let header = self.build(|v| {
            v.modifier(keyword);
            v.visit(ty);
        });
        let name = self.token_piece(name);
        let piece = self.variable_piece(header, &[name], ty.is_some());
        self.add(piece);
    }

    pub fn write_prefix(
        &mut self,
        operator: Option<TokenId>,
        operand: Option<NodeId>,
        space: bool,
    ) {
        let write = |v: &mut Self| {
            if space {
                v.modifier(operator);
            } else {
                v.token(operator);
            }
            v.visit(operand);
        };
        if self.style.is_3_7 {
            write(self);
        } else {
            let content = self.build(write);
            self.add_piece(Kind::Prefix(content));
        }
    }

    pub fn write_record(
        &mut self,
        list: Bracketed<'_>,
        const_keyword: Option<TokenId>,
        preserve_newlines: bool,
    ) {
        let is_positional = match list.elements {
            [only] => match self.ast.node(*only) {
                Node::PatternField(field) => field.name.is_none(),
                Node::RecordLiteralNamedField(_) => false,
                _ => true,
            },
            _ => false,
        };
        let commas = if is_positional {
            Commas::AlwaysTrailing
        } else {
            Commas::Trailing
        };
        self.write_collection(
            list,
            Collection {
                const_keyword,
                options: ListOptions {
                    style: ListStyle::commas(commas),
                    preserve_newlines,
                    ..ListOptions::default()
                },
                ..Collection::default()
            },
        );
    }

    pub fn write_type_list(&mut self, list: Bracketed<'_>) {
        self.write_list(
            list,
            ListOptions {
                style: ListStyle {
                    split_cost: 3,
                    ..ListStyle::commas(Commas::NonTrailing)
                },
                block_shaped: false,
                ..ListOptions::default()
            },
        );
    }

    pub fn write_type_test(
        &mut self,
        expression: NodeId,
        operators: [Option<TokenId>; 2],
        ty: NodeId,
    ) {
        if !self.style.is_3_13_or_later {
            let indent = if self.style.is_3_7 {
                Indent::Infix
            } else {
                Indent::Expression
            };
            self.write_infix(expression, operators, ty, indent);
            return;
        }
        let expression_piece = self.node_piece(expression);
        let operator = self.build(|v| {
            v.token(operators[0]);
            v.token(operators[1]);
        });
        let ty = self.node_piece(ty);
        self.add_piece(Kind::TypeTest {
            expression: expression_piece,
            operator,
            ty,
            can_block_split: self.ast.can_block_split(expression),
        });
    }

    fn write_body_modifiers(&mut self, keyword: Option<TokenId>, star: Option<TokenId>) {
        self.soft_token(keyword);
        self.soft_token(star);
        if keyword.is_some() {
            self.space();
        }
    }

    pub fn write_block_function_body(&mut self, body: &BlockFunctionBody) {
        self.space();
        self.write_body_modifiers(body.keyword, body.star);
        self.visit(body.block);
    }

    pub fn write_expression_function_body(&mut self, body: &ExpressionFunctionBody) {
        let operator = self.build(|v| {
            v.space();
            v.write_body_modifiers(body.keyword, body.star);
            v.token(body.function_definition);
        });
        let expression = self.node_piece_in(body.expression, Context::Assignment);
        if self.style.is_3_7 {
            let format = self.ast.block_format(body.expression);
            self.add_piece(Kind::OldAssign(OldAssign {
                left: None,
                operator,
                right: expression,
                can_block_split_left: false,
                can_block_split_right: format != BlockFormat::None,
                avoid_block_split_right: format == BlockFormat::Invocation,
            }));
        } else {
            let node = self.ast.node(body.expression);
            let piece = self.pieces.add(Kind::Assign {
                left: operator,
                right: expression,
                avoid_split: matches!(node, Node::ListLiteral(_) | Node::SetOrMapLiteral(_)),
            });
            if let Node::FunctionExpression(function) = node
                && matches!(
                    self.ast.node(function.body),
                    Node::ExpressionFunctionBody(_)
                )
            {
                self.pieces.pin(piece, SPLIT);
            }
            self.add(piece);
        }
        self.token(body.semicolon);
    }

    fn write_operator(&mut self, operator: TokenId) {
        if self.ast.kind(operator) != TokenKind::Colon {
            self.space();
        }
        self.token(operator);
    }

    pub fn write_assignment(&mut self, left: NodeId, operator: TokenId, right: NodeId) {
        if self.style.is_3_7 {
            let can_block_split_left = matches!(
                self.ast.node(left),
                Node::MethodInvocation(_) | Node::PropertyAccess(_) | Node::PrefixedIdentifier(_)
            ) || self.ast.can_block_split(left);
            let left = self.node_piece(left);
            let operator = self.build(|v| v.write_operator(operator));
            let right_piece = self.node_piece_in(right, Context::Assignment);
            self.add_piece(Kind::OldAssign(OldAssign {
                left: Some(left),
                operator,
                right: right_piece,
                can_block_split_left,
                can_block_split_right: self.ast.can_block_split(right),
                avoid_block_split_right: false,
            }));
            return;
        }
        let left = self.build(|v| {
            v.visit(left);
            v.write_operator(operator);
        });
        let right = self.node_piece(right);
        let piece = self.assign_piece(left, right);
        self.add(piece);
    }

    pub fn write_token_assignment(&mut self, left: TokenId, assignment: Assignment) {
        let Assignment {
            operator,
            right,
            right_context,
        } = assignment;
        let piece = if self.style.is_3_7 {
            let operator = self.build(|v| v.write_operator(operator));
            let right_piece = self.node_piece_in(right, Context::Assignment);
            let left = self.token_piece(left);
            let can_block_split = self.ast.can_block_split(right);
            self.old_assign_piece(Some(left), operator, right_piece, can_block_split)
        } else {
            let left = self.build(|v| {
                v.token(left);
                v.write_operator(operator);
            });
            let right = self.node_piece_in(right, right_context);
            self.assign_piece(left, right)
        };
        self.add(piece);
    }
}
