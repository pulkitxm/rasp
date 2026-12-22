use super::arena::narrow;
use super::rule::Rule;
use super::visitor::Visitor;
use super::{cost, ext};
use crate::ast::{
    ExpressionFunctionBody, FormalParameterDefaultClause, FormalParameterList,
    FunctionTypedFormalParameterSuffix, GenericFunctionType, NamedType, Node, NodeId, NodeList,
    ParameterKind, RecordTypeAnnotation, RegularFormalParameter,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, Debug)]
pub(super) struct Signature {
    pub(super) metadata: NodeList,
    pub(super) external_keyword: Option<TokenId>,
    pub(super) modifier_keyword: Option<TokenId>,
    pub(super) return_type: Option<NodeId>,
    pub(super) property_keyword: Option<TokenId>,
    pub(super) operator_keyword: Option<TokenId>,
    pub(super) name: TokenId,
    pub(super) type_parameters: Option<NodeId>,
    pub(super) parameters: Option<NodeId>,
    pub(super) body: NodeId,
}

#[derive(Clone, Copy, Debug)]
struct InitializingParameter {
    metadata: NodeList,
    keywords: [Option<TokenId>; 3],
    ty: Option<NodeId>,
    target: [TokenId; 3],
    function_typed_suffix: Option<NodeId>,
    default_clause: Option<NodeId>,
    is_super: bool,
}

impl<'a> Visitor<'a> {
    pub(super) fn visit_type_or_parameter(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::NamedType(node) => self.visit_named_type(node),
            Node::GenericFunctionType(node) => self.visit_generic_function_type(node),
            Node::RecordTypeAnnotation(node) => self.visit_record_type(node),
            Node::RecordTypeAnnotationNamedField(node) => {
                self.visit_with_parameter_metadata(node.metadata, |visitor| {
                    visitor.visit(node.ty);
                    visitor.token_after(Self::space, Some(node.name));
                });
            }
            Node::RecordTypeAnnotationPositionalField(node) => {
                self.visit_with_parameter_metadata(node.metadata, |visitor| {
                    visitor.visit(node.ty);
                    visitor.token_after(Self::space, node.name);
                });
            }
            Node::TypeArgumentList(node) => {
                self.visit_generic_list(node.left_bracket, node.arguments, node.right_bracket);
            }
            Node::TypeParameterList(node) => {
                self.visit_generic_list(
                    node.left_bracket,
                    node.type_parameters,
                    node.right_bracket,
                );
            }
            Node::TypeParameter(node) => {
                self.visit_with_parameter_metadata(node.metadata, |visitor| {
                    visitor.token(node.name);
                    if node.extends_keyword.is_some() {
                        visitor.token_after(Self::space, node.extends_keyword);
                        visitor.space();
                    }
                    visitor.visit_opt(node.bound);
                });
            }
            Node::FormalParameterList(node) => self.visit_formal_parameters(id, node, true),
            Node::RegularFormalParameter(node) => {
                self.visit_with_parameter_metadata(node.metadata, |visitor| {
                    visitor.visit_regular_parameter(node);
                });
            }
            Node::FieldFormalParameter(node) => {
                self.visit_initializing_parameter(InitializingParameter {
                    metadata: node.metadata,
                    keywords: [
                        node.required_keyword,
                        node.covariant_keyword,
                        node.const_final_or_var_keyword,
                    ],
                    ty: node.ty,
                    target: [node.this_keyword, node.period, node.name],
                    function_typed_suffix: node.function_typed_suffix,
                    default_clause: node.default_clause,
                    is_super: false,
                });
            }
            Node::SuperFormalParameter(node) => {
                self.visit_initializing_parameter(InitializingParameter {
                    metadata: node.metadata,
                    keywords: [
                        node.required_keyword,
                        node.covariant_keyword,
                        node.const_final_or_var_keyword,
                    ],
                    ty: node.ty,
                    target: [node.super_keyword, node.period, node.name],
                    function_typed_suffix: node.function_typed_suffix,
                    default_clause: node.default_clause,
                    is_super: true,
                });
            }
            Node::FunctionTypedFormalParameterSuffix(node) => {
                self.visit_parameter_signature(node.type_parameters, Some(node.formal_parameters));
                self.token_opt(node.question);
            }
            Node::FormalParameterDefaultClause(node) => self.visit_default_clause(node),
            Node::BlockFunctionBody(node) => {
                self.space();
                self.token_opt(node.keyword);
                self.token_opt(node.star);
                if node.keyword.is_some() {
                    self.space();
                }
                self.visit(node.block);
            }
            Node::ExpressionFunctionBody(node) => self.visit_expression_body(id, node),
            Node::EmptyFunctionBody(node) => self.token(node.semicolon),
            Node::NativeFunctionBody(node) => {
                self.simple_statement(node.semicolon, |visitor| {
                    visitor
                        .builder
                        .nest_expression_now(super::indent::EXPRESSION);
                    visitor.solo_split();
                    visitor.token(node.native_keyword);
                    visitor.visit_after(Self::space, node.string_literal);
                    visitor.builder.unnest();
                });
            }
            _ => return false,
        }
        true
    }

    fn visit_named_type(&mut self, node: &NamedType) {
        if let Some(prefix) = node.import_prefix
            && let Node::ImportPrefixReference(prefix) = self.node(prefix)
        {
            self.builder.start_span();
            self.token(prefix.name);
            self.solo_zero_split();
            self.token(prefix.period);
            self.token(node.name);
            self.builder.end_span();
        } else {
            self.token(node.name);
        }
        self.visit_opt(node.type_arguments);
        self.token_opt(node.question);
    }

    fn visit_generic_function_type(&mut self, node: &GenericFunctionType) {
        self.builder.start_lazy_rule();
        self.builder.nest_expression();
        self.visit_before(node.return_type, Self::soft_split);
        self.token(node.function_keyword);
        self.builder.unnest();
        self.builder.end_rule();
        self.visit_parameter_signature(node.type_parameters, Some(node.parameters));
        self.token_opt(node.question);
    }

    fn visit_record_type(&mut self, node: &RecordTypeAnnotation) {
        let positional = self.list(node.positional_fields);
        let named = match node.named_fields.map(|named| self.node(named)) {
            Some(Node::RecordTypeAnnotationNamedFields(named)) => Some(named),
            _ => None,
        };
        self.token(node.left_parenthesis);
        if positional.is_empty() && named.is_none() {
            if ext::has_comments_before(self.ast, node.right_parenthesis) {
                self.solo_zero_split();
            }
            self.token(node.right_parenthesis);
            self.token_opt(node.question);
            return;
        }
        self.builder.start_rule();
        if let Some(named) = named
            && positional.is_empty()
        {
            self.token(named.left_bracket);
        }
        self.builder.start_block(None, true, false);
        self.visit_record_fields(positional);
        let mut closing = node.right_parenthesis;
        let mut force = positional.len() > 1 && ext::ends_with_comma(self.ast, positional);
        if let Some(named) = named {
            if !positional.is_empty() {
                self.space();
                self.token(named.left_bracket);
            }
            let fields = self.list(named.fields);
            self.visit_record_fields(fields);
            closing = named.right_bracket;
            force = ext::ends_with_comma(self.ast, fields);
        }
        if ext::has_comments_before(self.ast, closing) {
            self.newline();
            _ = self.write_preceding_comments(closing);
        }
        self.builder.end_block(force);
        self.builder.end_rule();
        self.write_token_text(closing);
        if named.is_some() {
            self.token(node.right_parenthesis);
        }
        self.token_opt(node.question);
    }

    fn visit_record_fields(&mut self, fields: &[NodeId]) {
        for (i, &field) in fields.iter().enumerate() {
            _ = self.builder.split(false, i > 0);
            self.visit(field);
            self.write_comma_after(field);
        }
    }

    fn visit_with_parameter_metadata(
        &mut self,
        metadata: NodeList,
        parameter: impl FnOnce(&mut Self),
    ) {
        if metadata.is_empty() {
            parameter(self);
            return;
        }
        self.builder.start_lazy_rule();
        self.visit_each_before(metadata, Self::soft_split);
        parameter(self);
        self.builder.end_rule();
    }

    fn visit_generic_list(&mut self, left: TokenId, nodes: NodeList, right: TokenId) {
        let rule = self.builder.start_new_lazy_rule(Rule::type_argument());
        self.builder.start_span();
        self.builder.nest_expression();
        self.token(left);
        let split = self.zero_split();
        self.builder.arena.before_argument(rule, split);
        self.builder.start_block_argument_nesting();
        let nodes = self.list(nodes);
        for (i, &node) in nodes.iter().enumerate() {
            self.visit(node);
            if i + 1 < nodes.len() {
                self.write_comma_after(node);
                let split = self.split();
                self.builder.arena.before_argument(rule, split);
            }
        }
        self.token(right);
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
        self.builder.end_span();
        self.builder.end_rule();
    }

    pub(super) fn visit_parameter_signature(
        &mut self,
        type_parameters: Option<NodeId>,
        parameters: Option<NodeId>,
    ) {
        self.builder.nest_expression();
        self.visit_opt(type_parameters);
        if let Some(id) = parameters
            && let Node::FormalParameterList(list) = self.node(id)
        {
            self.visit_formal_parameters(id, list, false);
        }
        self.builder.unnest();
    }

    fn parameter_kind(&self, parameter: NodeId) -> ParameterKind {
        match self.node(parameter) {
            Node::RegularFormalParameter(node) => node.kind,
            Node::FieldFormalParameter(node) => node.kind,
            Node::SuperFormalParameter(node) => node.kind,
            _ => ParameterKind::RequiredPositional,
        }
    }

    pub(super) fn is_optional_parameter(&self, parameter: NodeId) -> bool {
        let kind = self.parameter_kind(parameter);
        kind.is_named() || kind.is_optional_positional()
    }

    fn visit_formal_parameters(&mut self, id: NodeId, node: &FormalParameterList, nest: bool) {
        let parameters = self.list(node.parameters);
        if parameters.is_empty() {
            self.token(node.left_parenthesis);
            if ext::has_comments_before(self.ast, node.right_parenthesis) {
                self.solo_zero_split();
            }
            self.token(node.right_parenthesis);
            return;
        }
        if ext::ends_with_comma(self.ast, parameters) {
            self.visit_trailing_comma_parameters(node, parameters);
            return;
        }
        let (optional, required): (Vec<NodeId>, Vec<NodeId>) = parameters
            .iter()
            .partition(|&&parameter| self.is_optional_parameter(parameter));
        if nest {
            self.builder.nest_expression();
        }
        self.token(node.left_parenthesis);
        let mut positional_rule = None;
        if !required.is_empty() {
            let count = narrow(required.len());
            let rule = self
                .builder
                .start_new_rule(Rule::positional(None, count, 0, 0));
            positional_rule = Some(rule);
            let split = if ext::is_function_expression_body(self.ast, id) {
                super::arena::ChunkId::DUMMY
            } else {
                self.zero_split()
            };
            self.builder.arena.before_argument(rule, split);
            self.builder.start_block_argument_nesting();
            self.builder.start_span();
            self.visit_parameters(&required, rule);
            self.builder.end_block_argument_nesting();
            self.builder.end_span();
            self.builder.end_rule();
        }
        if !optional.is_empty() {
            let rule = self.builder.add_rule(Rule::named(None, 0, 0));
            if let Some(positional) = positional_rule {
                self.builder.arena.add_named_constraints(positional, rule);
            }
            self.builder.start_existing_rule(rule);
            self.builder.start_block_argument_nesting();
            let split = self.builder.split(true, !required.is_empty());
            self.builder.arena.before_argument(rule, split);
            self.token_opt(node.left_delimiter);
            self.visit_parameters(&optional, rule);
            self.builder.end_block_argument_nesting();
            self.builder.end_rule();
            self.token_opt(node.right_delimiter);
        }
        self.token(node.right_parenthesis);
        if nest {
            self.builder.unnest();
        }
    }

    fn visit_parameters(&mut self, parameters: &[NodeId], rule: super::arena::RuleId) {
        for (i, &parameter) in parameters.iter().enumerate() {
            self.visit(parameter);
            self.write_comma_after(parameter);
            if i + 1 < parameters.len() {
                let split = self.split();
                self.builder.arena.before_argument(rule, split);
            }
        }
    }

    fn visit_trailing_comma_parameters(
        &mut self,
        node: &FormalParameterList,
        parameters: &[NodeId],
    ) {
        self.builder.start_hard_rule();
        self.token(node.left_parenthesis);
        let first_optional = parameters
            .iter()
            .position(|&parameter| self.is_optional_parameter(parameter));
        if first_optional == Some(0) {
            self.token_opt(node.left_delimiter);
        }
        self.builder.start_block(None, true, false);
        for (i, &parameter) in parameters.iter().enumerate() {
            self.newline();
            self.visit(parameter);
            self.write_comma_after(parameter);
            if first_optional == Some(i + 1) {
                self.space();
                self.token_opt(node.left_delimiter);
            }
        }
        let first_delimiter = node.right_delimiter.unwrap_or(node.right_parenthesis);
        if ext::has_comments_before(self.ast, first_delimiter) {
            self.newline();
            _ = self.write_preceding_comments(first_delimiter);
        }
        self.builder.end_block(true);
        self.builder.end_rule();
        self.write_token_text(first_delimiter);
        if first_delimiter != node.right_parenthesis {
            self.token(node.right_parenthesis);
        }
    }

    fn begin_parameter(&mut self, required: Option<TokenId>, covariant: Option<TokenId>) {
        _ = self
            .builder
            .start_new_lazy_rule(Rule::simple(cost::PARAMETER_TYPE));
        self.builder.nest_expression();
        self.modifier(required);
        self.modifier(covariant);
    }

    fn end_parameter(&mut self) {
        self.builder.unnest();
        self.builder.end_rule();
    }

    fn visit_regular_parameter(&mut self, node: &RegularFormalParameter) {
        if let Some(suffix) = node.function_typed_suffix
            && let Node::FunctionTypedFormalParameterSuffix(suffix) = self.node(suffix)
        {
            self.modifier(node.required_keyword);
            self.modifier(node.covariant_keyword);
            self.visit_before(node.ty, Self::space);
            self.builder.start_span();
            self.token_opt(node.name);
            self.visit_parameter_signature(suffix.type_parameters, Some(suffix.formal_parameters));
            self.token_opt(suffix.question);
            self.builder.end_span();
        } else {
            self.begin_parameter(node.required_keyword, node.covariant_keyword);
            self.modifier(node.const_final_or_var_keyword);
            self.visit_opt(node.ty);
            if node.name.is_some() {
                self.separate_type_and_variable(node.ty, false);
            }
            self.token_opt(node.name);
            self.end_parameter();
        }
        self.visit_opt(node.default_clause);
    }

    fn visit_initializing_parameter(&mut self, node: InitializingParameter) {
        self.visit_with_parameter_metadata(node.metadata, |visitor| {
            let [required, covariant, keyword] = node.keywords;
            visitor.begin_parameter(required, covariant);
            visitor.modifier(keyword);
            if node.is_super {
                visitor.visit_before(node.ty, Self::soft_split);
            } else {
                visitor.visit_opt(node.ty);
                visitor.separate_type_and_variable(node.ty, false);
            }
            for token in node.target {
                visitor.token(token);
            }
            if let Some(suffix) = node.function_typed_suffix
                && let Node::FunctionTypedFormalParameterSuffix(suffix) = visitor.node(suffix)
            {
                visitor.visit_suffix_inline(suffix);
            }
            visitor.end_parameter();
            visitor.visit_opt(node.default_clause);
        });
    }

    fn visit_suffix_inline(&mut self, suffix: &FunctionTypedFormalParameterSuffix) {
        self.visit_opt(suffix.type_parameters);
        self.visit(suffix.formal_parameters);
        self.token_opt(suffix.question);
    }

    fn visit_default_clause(&mut self, node: &FormalParameterDefaultClause) {
        self.builder.start_span();
        self.builder.nest_expression();
        if self.ast.kind(node.separator) == TokenKind::Eq {
            self.space();
        }
        self.token(node.separator);
        let cost = self.assignment_cost(node.value);
        _ = self.solo_split_rule(cost);
        self.visit(node.value);
        self.builder.unnest();
        self.builder.end_span();
    }

    pub(super) fn separate_type_and_variable(&mut self, ty: Option<NodeId>, is_solo: bool) {
        let Some(ty) = ty else {
            return;
        };
        let is_block_type = match self.node(ty) {
            Node::GenericFunctionType(function) => match self.node(function.parameters) {
                Node::FormalParameterList(list) => {
                    ext::ends_with_comma(self.ast, self.list(list.parameters))
                }
                _ => false,
            },
            Node::RecordTypeAnnotation(_) => true,
            _ => false,
        };
        if is_block_type {
            self.space();
        } else if is_solo {
            self.solo_split();
        } else {
            _ = self.split();
        }
    }

    fn visit_expression_body(&mut self, id: NodeId, node: &ExpressionFunctionBody) {
        self.space();
        self.token_opt(node.keyword);
        self.token_opt(node.star);
        if node.keyword.is_some() || node.star.is_some() {
            self.space();
        }
        let is_lambda = ext::is_function_expression_body(self.ast, id);
        if is_lambda {
            self.builder.start_span();
        }
        self.token(node.function_definition);
        _ = self.split();
        let is_binary = matches!(self.node(node.expression), Node::BinaryExpression(_));
        if !is_binary {
            self.builder.end_rule();
        }
        if is_lambda {
            self.builder.end_span();
        }
        let in_trailing_comma_list = self.ast.parent(id).is_some_and(|parent| {
            matches!(self.node(parent), Node::FunctionExpression(_))
                && ext::is_trailing_comma_argument(self.ast, parent)
        });
        if !in_trailing_comma_list {
            self.builder.start_block_argument_nesting();
        }
        self.builder.start_span();
        self.visit(node.expression);
        self.builder.end_span();
        if !in_trailing_comma_list {
            self.builder.end_block_argument_nesting();
        }
        if is_binary {
            self.builder.end_rule();
        }
        self.token_opt(node.semicolon);
    }

    pub(super) fn visit_function_body(
        &mut self,
        type_parameters: Option<NodeId>,
        parameters: Option<NodeId>,
        body: NodeId,
        before_body: impl FnOnce(&mut Self),
    ) {
        let is_expression = self.is_expression_body(body);
        if is_expression {
            self.builder.nest_expression();
            _ = self.builder.start_new_lazy_rule(Rule::simple(cost::ARROW));
        }
        self.visit_parameter_signature(type_parameters, parameters);
        before_body(self);
        self.visit(body);
        if is_expression {
            self.builder.unnest();
        }
    }

    fn is_expression_body(&self, body: NodeId) -> bool {
        matches!(self.node(body), Node::ExpressionFunctionBody(_))
    }

    pub(super) fn visit_function_or_method(&mut self, node: Signature) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.builder.start_span();
        self.modifier(node.external_keyword);
        self.modifier(node.modifier_keyword);
        self.visit_before(node.return_type, Self::solo_split);
        self.modifier(node.property_keyword);
        self.modifier(node.operator_keyword);
        self.token(node.name);
        self.builder.end_span();
        let is_expression = self.is_expression_body(node.body);
        self.visit_function_body(
            node.type_parameters,
            node.parameters,
            node.body,
            |visitor| {
                if !is_expression {
                    visitor.builder.unnest();
                }
            },
        );
        if is_expression {
            self.builder.unnest();
        }
    }
}
