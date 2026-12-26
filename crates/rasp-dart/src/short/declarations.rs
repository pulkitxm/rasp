use super::functions::Signature;
use super::rule::Rule;
use super::visitor::Visitor;
use super::{ext, indent};
use crate::ast::{
    BlockEnumBody, ClassDeclaration, ClassTypeAlias, CompilationUnit, Configuration,
    ConstructorDeclaration, EnumConstantDeclaration, EnumDeclaration, ExtensionDeclaration,
    ExtensionTypeDeclaration, FieldDeclaration, GenericTypeAlias, ImportDirective,
    MixinDeclaration, Node, NodeId, NodeList, PrimaryConstructorBody, VariableDeclaration,
    VariableDeclarationList,
};
use crate::token::{TokenId, TokenKind};

impl<'a> Visitor<'a> {
    pub(super) fn visit_declaration(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::CompilationUnit(node) => self.visit_compilation_unit(node),
            Node::ScriptTag(node) => {
                self.write_text(self.ast.lexeme(node.script_tag).trim(), node.script_tag);
                self.two_newlines();
            }
            Node::ClassDeclaration(node) => self.visit_class_declaration(node),
            Node::ClassTypeAlias(node) => self.visit_class_type_alias(node),
            Node::MixinDeclaration(node) => self.visit_mixin_declaration(node),
            Node::EnumDeclaration(node) => self.visit_enum_declaration(node),
            Node::ExtensionDeclaration(node) => self.visit_extension_declaration(node),
            Node::ExtensionTypeDeclaration(node) => self.visit_extension_type(node),
            Node::NameWithTypeParameters(node) => {
                self.token(node.type_name);
                self.visit_opt(node.type_parameters);
            }
            Node::PrimaryConstructorDeclaration(node) => {
                self.modifier(node.const_keyword);
                self.token(node.type_name);
                self.visit_opt(node.type_parameters);
                self.visit_opt(node.constructor_name);
                self.visit(node.formal_parameters);
            }
            Node::PrimaryConstructorName(node) => {
                self.token(node.period);
                self.token(node.name);
            }
            Node::BlockClassBody(node) => {
                self.visit_body(node.left_bracket, node.members, node.right_bracket);
            }
            Node::BlockEnumBody(body) => self.visit_enum_body(id, body),
            Node::EmptyClassBody(node) => self.token(node.semicolon),
            Node::EmptyEnumBody(node) => self.token(node.semicolon),
            Node::EnumConstantDeclaration(node) => self.visit_enum_constant(node),
            Node::ExtendsClause(node) => {
                self.solo_split();
                self.token(node.extends_keyword);
                self.space();
                self.visit(node.superclass);
            }
            Node::WithClause(node) => self.visit_combinator(node.with_keyword, node.mixin_types),
            Node::ImplementsClause(node) => {
                self.visit_combinator(node.implements_keyword, node.interfaces);
            }
            Node::MixinOnClause(node) => {
                self.visit_combinator(node.on_keyword, node.superclass_constraints);
            }
            Node::ShowCombinator(node) => self.visit_combinator(node.keyword, node.names),
            Node::HideCombinator(node) => self.visit_combinator(node.keyword, node.names),
            Node::NativeClause(node) => {
                self.token(node.native_keyword);
                self.visit_after(Self::space, node.name);
            }
            Node::DottedName(node) => {
                for &token in self.ast.token_list(node.tokens) {
                    self.token(token);
                }
            }
            Node::Configuration(node) => self.visit_configuration(node),
            _ => return self.visit_member(id, node),
        }
        true
    }

    fn visit_member(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::FunctionDeclaration(node) => {
                if let Node::FunctionExpression(function) = self.node(node.function_expression) {
                    self.visit_function_or_method(Signature {
                        metadata: node.metadata,
                        external_keyword: node.external_keyword,
                        modifier_keyword: None,
                        return_type: node.return_type,
                        property_keyword: node.property_keyword,
                        operator_keyword: None,
                        name: node.name,
                        type_parameters: function.type_parameters,
                        parameters: function.parameters,
                        body: function.body,
                    });
                }
            }
            Node::MethodDeclaration(node) => self.visit_function_or_method(Signature {
                metadata: node.metadata,
                external_keyword: node.external_keyword,
                modifier_keyword: node.modifier_keyword,
                return_type: node.return_type,
                property_keyword: node.property_keyword,
                operator_keyword: node.operator_keyword,
                name: node.name,
                type_parameters: node.type_parameters,
                parameters: node.parameters,
                body: node.body,
            }),
            Node::ConstructorDeclaration(node) => self.visit_constructor(node),
            Node::PrimaryConstructorBody(node) => self.visit_primary_constructor_body(node),
            Node::ConstructorFieldInitializer(node) => {
                self.builder.nest_expression();
                self.token_opt(node.this_keyword);
                self.token_opt(node.period);
                self.visit(node.field_name);
                self.visit_assignment(node.equals, node.expression, false);
                self.builder.unnest();
            }
            Node::SuperConstructorInvocation(node) => {
                self.builder.start_span();
                self.token(node.super_keyword);
                self.token_opt(node.period);
                self.visit_opt(node.constructor_name);
                self.visit(node.argument_list);
                self.builder.end_span();
            }
            Node::RedirectingConstructorInvocation(node) => {
                self.builder.start_span();
                self.token(node.this_keyword);
                self.token_opt(node.period);
                self.visit_opt(node.constructor_name);
                self.visit(node.argument_list);
                self.builder.end_span();
            }
            Node::AssertInitializer(node) => {
                self.token(node.assert_keyword);
                self.visit_assertion(
                    node.left_parenthesis,
                    (node.condition, node.message),
                    node.right_parenthesis,
                    true,
                );
            }
            Node::FieldDeclaration(node) => self.visit_field_declaration(node),
            Node::TopLevelVariableDeclaration(node) => {
                self.visit_metadata(node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.modifier(node.external_keyword);
                    visitor.visit(node.variables);
                });
            }
            Node::VariableDeclarationList(node) => self.visit_variable_list(node),
            Node::VariableDeclaration(node) => self.visit_variable(id, node),
            Node::FunctionTypeAlias(node) => {
                self.visit_metadata(node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.token(node.typedef_keyword);
                    visitor.space();
                    visitor.visit_before(node.return_type, Self::space);
                    visitor.token(node.name);
                    visitor.visit_opt(node.type_parameters);
                    visitor.visit(node.parameters);
                });
            }
            Node::GenericTypeAlias(node) => self.visit_generic_type_alias(node),
            _ => return self.visit_directive(id, node),
        }
        true
    }

    fn visit_directive(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::LibraryDirective(node) => {
                self.visit_directive_metadata(id, node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.token(node.library_keyword);
                    visitor.visit_after(Self::space, node.name);
                });
            }
            Node::ImportDirective(node) => self.visit_import(id, node),
            Node::ExportDirective(node) => {
                self.visit_directive_metadata(id, node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.token(node.export_keyword);
                    visitor.space();
                    visitor.visit(node.uri);
                    visitor.visit_configurations(node.configurations);
                    visitor.visit_combinators(node.combinators);
                });
            }
            Node::PartDirective(node) => {
                self.visit_directive_metadata(id, node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.token(node.part_keyword);
                    visitor.space();
                    visitor.visit(node.uri);
                });
            }
            Node::PartOfDirective(node) => {
                self.visit_directive_metadata(id, node.metadata);
                self.simple_statement(node.semicolon, |visitor| {
                    visitor.token(node.part_keyword);
                    visitor.space();
                    visitor.token(node.of_keyword);
                    visitor.space();
                    visitor.visit_opt(node.library_name);
                    visitor.visit_opt(node.uri);
                });
            }
            _ => return self.visit_type_or_parameter(id, node),
        }
        true
    }

    fn visit_compilation_unit(&mut self, node: &CompilationUnit) {
        self.visit_opt(node.script_tag);
        let mut directives = self.list(node.directives);
        if let Some((&first, rest)) = directives.split_first()
            && matches!(self.node(first), Node::LibraryDirective(_))
        {
            self.visit(first);
            self.two_newlines();
            directives = rest;
        }
        self.visit_between(directives, Self::one_or_two_newlines);
        let mut needs_double = true;
        for &declaration in self.list(node.declarations) {
            let has_body = matches!(
                self.node(declaration),
                Node::ClassDeclaration(_)
                    | Node::EnumDeclaration(_)
                    | Node::ExtensionDeclaration(_)
            );
            if has_body || needs_double {
                self.two_newlines();
            } else {
                self.one_or_two_newlines();
            }
            self.visit(declaration);
            needs_double = has_body || ext::has_non_empty_body(self.ast, declaration);
        }
    }

    fn visit_directive_metadata(&mut self, id: NodeId, metadata: NodeList) {
        let is_first = match self.ast.parent(id).map(|parent| self.node(parent)) {
            Some(Node::CompilationUnit(unit)) => self.list(unit.directives).first() == Some(&id),
            _ => false,
        };
        self.visit_between(self.list(metadata), Self::newline);
        if metadata.is_empty() {
            return;
        }
        if is_first {
            self.one_or_two_newlines();
        } else {
            self.newline();
        }
    }

    fn visit_import(&mut self, id: NodeId, node: &ImportDirective) {
        self.visit_directive_metadata(id, node.metadata);
        self.simple_statement(node.semicolon, |visitor| {
            visitor.token(node.import_keyword);
            visitor.space();
            visitor.visit(node.uri);
            visitor.visit_configurations(node.configurations);
            if node.as_keyword.is_some() {
                visitor.solo_split();
                visitor.token_before(node.deferred_keyword, Self::space);
                visitor.token_opt(node.as_keyword);
                visitor.space();
                visitor.visit_opt(node.prefix);
            }
            visitor.visit_combinators(node.combinators);
        });
    }

    fn visit_configurations(&mut self, configurations: NodeList) {
        if configurations.is_empty() {
            return;
        }
        self.builder.start_rule();
        for &configuration in self.list(configurations) {
            _ = self.split();
            self.visit(configuration);
        }
        self.builder.end_rule();
    }

    fn visit_configuration(&mut self, node: &Configuration) {
        self.token(node.if_keyword);
        self.space();
        self.token(node.left_parenthesis);
        self.visit(node.name);
        if node.equal_token.is_some() {
            self.builder.nest_expression();
            self.space();
            self.token_opt(node.equal_token);
            self.solo_split();
            self.visit_opt(node.value);
            self.builder.unnest();
        }
        self.token(node.right_parenthesis);
        self.space();
        self.visit(node.uri);
    }

    fn visit_combinators(&mut self, combinators: NodeList) {
        _ = self.builder.start_new_rule(Rule::combinator());
        for &combinator in self.list(combinators) {
            self.visit(combinator);
        }
        self.builder.end_rule();
    }

    fn visit_combinator(&mut self, keyword: TokenId, nodes: NodeList) {
        let rule = self.builder.rule();
        let split = self.split();
        self.builder.arena.add_combinator(rule, split);
        self.builder.nest_expression();
        self.token(keyword);
        for &node in self.list(nodes) {
            let split = self.split();
            self.builder.arena.add_name(rule, split);
            self.visit_with_next_comma(node);
        }
        self.builder.unnest();
    }

    fn visit_clauses(&mut self, clauses: [Option<NodeId>; 2]) {
        _ = self.builder.start_new_rule(Rule::combinator());
        for clause in clauses {
            self.visit_opt(clause);
        }
        self.builder.end_rule();
    }

    fn visit_type_body(&mut self, body: NodeId) {
        if !matches!(
            self.node(body),
            Node::EmptyClassBody(_) | Node::EmptyEnumBody(_)
        ) {
            self.space();
        }
        self.builder.unnest();
        self.visit(body);
    }

    fn visit_class_declaration(&mut self, node: &ClassDeclaration) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.modifier(node.abstract_keyword);
        self.modifier(node.base_keyword);
        self.modifier(node.interface_keyword);
        self.modifier(node.final_keyword);
        self.modifier(node.sealed_keyword);
        self.modifier(node.mixin_keyword);
        self.token(node.class_keyword);
        self.space();
        self.visit(node.name_part);
        self.visit_opt(node.extends_clause);
        self.visit_clauses([node.with_clause, node.implements_clause]);
        self.visit_after(Self::space, node.native_clause);
        self.visit_type_body(node.body);
    }

    fn visit_class_type_alias(&mut self, node: &ClassTypeAlias) {
        self.visit_metadata(node.metadata);
        self.simple_statement(node.semicolon, |visitor| {
            visitor.modifier(node.abstract_keyword);
            visitor.modifier(node.base_keyword);
            visitor.modifier(node.interface_keyword);
            visitor.modifier(node.final_keyword);
            visitor.modifier(node.sealed_keyword);
            visitor.modifier(node.mixin_keyword);
            visitor.token(node.typedef_keyword);
            visitor.space();
            visitor.token(node.name);
            visitor.visit_opt(node.type_parameters);
            visitor.space();
            visitor.token(node.equals);
            visitor.space();
            visitor.visit(node.superclass);
            visitor.visit_clauses([Some(node.with_clause), node.implements_clause]);
        });
    }

    fn visit_mixin_declaration(&mut self, node: &MixinDeclaration) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.modifier(node.base_keyword);
        self.token(node.mixin_keyword);
        self.space();
        self.token(node.name);
        self.visit_opt(node.type_parameters);
        let mut on_clause = node.on_clause;
        if let Some(clause) = on_clause
            && let Node::MixinOnClause(clause) = self.node(clause)
            && let &[superclass] = self.list(clause.superclass_constraints)
        {
            on_clause = None;
            self.solo_split();
            self.token(clause.on_keyword);
            self.space();
            self.visit(superclass);
        }
        self.visit_clauses([on_clause, node.implements_clause]);
        self.visit_type_body(node.body);
    }

    fn visit_enum_declaration(&mut self, node: &EnumDeclaration) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.token(node.enum_keyword);
        self.space();
        self.visit(node.name_part);
        self.visit_clauses([node.with_clause, node.implements_clause]);
        self.visit_type_body(node.body);
    }

    fn visit_enum_body(&mut self, id: NodeId, node: &BlockEnumBody) {
        self.begin_body(node.left_bracket, true);
        self.visit_comma_separated(node.constants, Self::split_or_two_newlines);
        let constants = self.list(node.constants);
        let Some(&last) = constants.last() else {
            self.fail(id, "an enum needs at least one constant".into());
            return;
        };
        let trailing_comma = ext::comma_after(self.ast, last);
        if trailing_comma.is_some() {
            self.builder.force_rules();
        }
        let after = trailing_comma.unwrap_or_else(|| self.ast.end(last));
        let after = self.ast.next(after);
        let semicolon = (self.ast.kind(after) == TokenKind::Semicolon).then_some(after);
        if let Some(semicolon) = semicolon {
            if trailing_comma.is_some() {
                self.newline();
            }
            self.token(semicolon);
            if !node.members.is_empty() {
                self.two_newlines();
            }
        }
        self.visit_body_contents(self.list(node.members));
        self.end_body(
            node.right_bracket,
            semicolon.is_some()
                || trailing_comma.is_some()
                || !node.members.is_empty()
                || ext::contains_line_comments(self.ast, constants),
        );
    }

    fn visit_enum_constant(&mut self, node: &EnumConstantDeclaration) {
        self.visit_metadata(node.metadata);
        self.token(node.name);
        let Some(arguments) = node.arguments else {
            return;
        };
        let Node::EnumConstantArguments(arguments) = self.node(arguments) else {
            return;
        };
        self.builder.nest_expression();
        self.visit_opt(arguments.type_arguments);
        if let Some(selector) = arguments.constructor_selector
            && let Node::ConstructorSelector(selector) = self.node(selector)
        {
            self.token(selector.period);
            self.visit(selector.name);
        }
        self.visit_argument_list(arguments.argument_list, false);
        self.builder.unnest();
    }

    fn visit_extension_declaration(&mut self, node: &ExtensionDeclaration) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.token(node.extension_keyword);
        self.token_after(Self::space, node.name);
        self.visit_opt(node.type_parameters);
        if let Some(clause) = node.on_clause
            && let Node::ExtensionOnClause(clause) = self.node(clause)
        {
            self.solo_split();
            self.token(clause.on_keyword);
            self.space();
            self.visit(clause.extended_type);
        }
        self.visit_type_body(node.body);
    }

    fn visit_extension_type(&mut self, node: &ExtensionTypeDeclaration) {
        self.visit_metadata(node.metadata);
        self.builder.nest_expression();
        self.token(node.extension_keyword);
        self.space();
        self.token(node.type_keyword);
        self.space();
        self.visit(node.name_part);
        self.visit_clauses([node.implements_clause, None]);
        self.visit_type_body(node.body);
    }

    fn visit_field_declaration(&mut self, node: &FieldDeclaration) {
        self.visit_metadata(node.metadata);
        self.simple_statement(node.semicolon, |visitor| {
            visitor.modifier(node.external_keyword);
            visitor.modifier(node.static_keyword);
            visitor.modifier(node.abstract_keyword);
            visitor.modifier(node.covariant_keyword);
            visitor.visit(node.fields);
        });
    }

    fn visit_variable_list(&mut self, node: &VariableDeclarationList) {
        self.visit_metadata(node.metadata);
        self.builder.start_span();
        self.modifier(node.late_keyword);
        self.modifier(node.keyword);
        self.visit_opt(node.ty);
        self.separate_type_and_variable(node.ty, true);
        self.builder.end_span();
        self.builder.start_rule();
        let has_multiple = node.variables.len() > 1;
        if has_multiple {
            self.builder.start_block_argument_nesting();
        }
        self.visit_comma_separated(node.variables, Self::soft_split);
        if has_multiple {
            self.builder.end_block_argument_nesting();
        }
        self.builder.end_rule();
    }

    fn visit_variable(&mut self, id: NodeId, node: &VariableDeclaration) {
        self.token(node.name);
        let (Some(equals), Some(initializer)) = (node.equals, node.initializer) else {
            return;
        };
        let has_multiple = match self.ast.parent(id).map(|parent| self.node(parent)) {
            Some(Node::VariableDeclarationList(list)) => list.variables.len() > 1,
            _ => false,
        };
        self.visit_assignment(equals, initializer, has_multiple);
    }

    fn visit_generic_type_alias(&mut self, node: &GenericTypeAlias) {
        self.visit_metadata(node.metadata);
        self.simple_statement(node.semicolon, |visitor| {
            visitor.token(node.typedef_keyword);
            visitor.space();
            visitor.builder.start_rule();
            visitor.token(node.name);
            visitor.visit_opt(node.type_parameters);
            _ = visitor.split();
            visitor.token(node.equals);
            visitor.builder.end_rule();
            visitor.space();
            visitor.visit(node.ty);
        });
    }

    fn visit_constructor(&mut self, node: &ConstructorDeclaration) {
        self.visit_metadata(node.metadata);
        self.modifier(node.external_keyword);
        self.modifier(node.const_keyword);
        self.modifier(node.new_keyword);
        self.modifier(node.factory_keyword);
        self.visit_opt(node.type_name);
        self.token_opt(node.period);
        self.token_opt(node.name);
        if !node.initializers.is_empty() {
            self.builder.start_rule();
        }
        if node.redirected_constructor.is_some() {
            self.builder.nest_expression();
        }
        self.visit_function_body(None, Some(node.parameters), node.body, |visitor| {
            if node.redirected_constructor.is_some() {
                visitor.token_after(Self::space, node.separator);
                visitor.solo_split();
                visitor.visit_comma_separated(node.initializers, Self::space);
                visitor.visit_opt(node.redirected_constructor);
                visitor.builder.unnest();
            } else if !node.initializers.is_empty() {
                visitor.visit_initializers(node);
                visitor.builder.end_rule();
            }
        });
    }

    fn visit_initializers(&mut self, node: &ConstructorDeclaration) {
        let parameters = match self.node(node.parameters) {
            Node::FormalParameterList(list) => self.list(list.parameters),
            _ => &[],
        };
        let last_with_comma = parameters
            .last()
            .filter(|_| ext::ends_with_comma(self.ast, parameters));
        if let Some(&last) = last_with_comma {
            self.space();
            if let Some(separator) = node.separator
                && node.initializers.len() > 1
            {
                let padding = if self.is_optional_parameter(last) {
                    " "
                } else {
                    "  "
                };
                self.write_text(padding, separator);
            }
            self.token_opt(node.separator);
            self.space();
            self.builder.indent(6);
        } else {
            self.builder.indent(indent::CONSTRUCTOR_INITIALIZER);
            _ = self.split();
            self.token_opt(node.separator);
            self.space();
            self.builder.indent(indent::BLOCK);
        }
        for (i, &initializer) in self.list(node.initializers).iter().enumerate() {
            if i > 0 {
                self.token(self.ast.previous(self.ast.begin(initializer)));
                self.newline();
            }
            self.visit(initializer);
        }
        self.builder.unindent();
        if last_with_comma.is_none() {
            self.builder.unindent();
        }
    }

    fn visit_primary_constructor_body(&mut self, node: &PrimaryConstructorBody) {
        self.visit_metadata(node.metadata);
        self.token(node.this_keyword);
        if !node.initializers.is_empty() {
            self.builder.start_rule();
            self.builder.indent(indent::CONSTRUCTOR_INITIALIZER);
            _ = self.split();
            self.token_opt(node.colon);
            self.space();
            self.visit_comma_separated(node.initializers, Self::space);
            self.builder.unindent();
            self.builder.end_rule();
        }
        self.visit(node.body);
    }
}
