use std::path::PathBuf;

use rasp_write::watched_time;

use super::libraries::Owner;
use super::names::{
    is_file_name, is_just_underscores, is_library_prefix, is_lower_camel_case, is_upper_camel_case,
};
use super::references::WILDCARDS;
use super::{Linter, comments};

use crate::ast::{Ast, Node, NodeId, NodeList, VariableDeclarationList};
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

const NODES_PER_CHECK: u32 = 256;

pub const RULES: &[&str] = &[
    "always_declare_return_types",
    "always_put_required_named_parameters_first",
    "always_use_package_imports",
    "avoid_bool_literals_in_conditional_expressions",
    "avoid_catches_without_on_clauses",
    "avoid_catching_errors",
    "avoid_empty_else",
    "avoid_escaping_inner_quotes",
    "avoid_field_initializers_in_const_classes",
    "avoid_final_parameters",
    "avoid_init_to_null",
    "avoid_js_rounded_ints",
    "avoid_multiple_declarations_per_line",
    "avoid_positional_boolean_parameters",
    "avoid_print",
    "avoid_private_typedef_functions",
    "avoid_relative_lib_imports",
    "avoid_return_types_on_setters",
    "avoid_returning_this",
    "avoid_setters_without_getters",
    "avoid_shadowing_type_parameters",
    "avoid_single_cascade_in_expression_statements",
    "avoid_types_as_parameter_names",
    "avoid_unused_constructor_parameters",
    "avoid_void_async",
    "camel_case_extensions",
    "camel_case_types",
    "combinators_ordering",
    "conditional_uri_does_not_exist",
    "constant_identifier_names",
    "control_flow_in_finally",
    "curly_braces_in_flow_control_structures",
    "dangling_library_doc_comments",
    "depend_on_referenced_packages",
    "deprecated_consistency",
    "directives_ordering",
    "document_ignores",
    "empty_catches",
    "empty_constructor_bodies",
    "empty_container_bodies",
    "empty_statements",
    "eol_at_end_of_file",
    "file_names",
    "flutter_style_todos",
    "hash_and_equals",
    "implementation_imports",
    "join_return_with_assignment",
    "leading_newlines_in_multiline_strings",
    "library_annotations",
    "library_names",
    "library_prefixes",
    "library_private_types_in_public_api",
    "lines_longer_than_80_chars",
    "literal_only_boolean_expressions",
    "missing_code_block_language_in_doc_comment",
    "missing_whitespace_between_adjacent_strings",
    "no_adjacent_strings_in_list",
    "no_leading_underscores_for_library_prefixes",
    "no_leading_underscores_for_local_identifiers",
    "no_literal_bool_comparisons",
    "no_self_assignments",
    "no_wildcard_variable_uses",
    "non_constant_identifier_names",
    "one_member_abstracts",
    "parameter_assignments",
    "prefer_adjacent_string_concatenation",
    "prefer_asserts_in_initializer_lists",
    "prefer_asserts_with_message",
    "prefer_conditional_assignment",
    "prefer_const_declarations",
    "prefer_constructors_over_static_methods",
    "prefer_final_in_for_each",
    "prefer_final_locals",
    "prefer_for_elements_to_map_fromiterable",
    "prefer_function_declarations_over_variables",
    "prefer_generic_function_type_aliases",
    "prefer_if_elements_to_conditional_expressions",
    "prefer_if_null_operators",
    "prefer_initializing_formals",
    "prefer_inlined_adds",
    "prefer_interpolation_to_compose_strings",
    "prefer_is_not_operator",
    "prefer_null_aware_method_calls",
    "prefer_single_quotes",
    "prefer_spread_collections",
    "prefer_typing_uninitialized_variables",
    "prefer_void_to_null",
    "provide_deprecation_message",
    "public_member_api_docs",
    "recursive_getters",
    "require_trailing_commas",
    "simple_directive_paths",
    "slash_for_doc_comments",
    "sort_constructors_first",
    "sort_unnamed_constructors_first",
    "test_types_in_equals",
    "throw_in_finally",
    "type_annotate_public_apis",
    "type_init_formals",
    "unintended_html_in_doc_comment",
    "unnecessary_brace_in_string_interps",
    "unnecessary_breaks",
    "unnecessary_const",
    "unnecessary_const_in_enum_constructor",
    "unnecessary_constructor_name",
    "unnecessary_getters_setters",
    "unnecessary_late",
    "unnecessary_library_directive",
    "unnecessary_library_name",
    "unnecessary_new",
    "unnecessary_null_in_if_null_operators",
    "unnecessary_overrides",
    "unnecessary_parenthesis",
    "unnecessary_primary_constructor_body",
    "unnecessary_raw_strings",
    "unnecessary_string_escapes",
    "unnecessary_this",
    "unnecessary_type_name_in_constructor",
    "unnecessary_underscores",
    "use_enums",
    "use_function_type_syntax_for_parameters",
    "use_is_even_rather_than_modulo",
    "use_null_aware_elements",
    "use_raw_strings",
    "use_rethrow_when_possible",
    "use_setters_to_change_properties",
    "use_string_buffers",
    "use_string_in_part_of_directives",
    "use_to_and_as_if_applicable",
    "valid_regexps",
];

pub(super) fn directives(ast: &Ast) -> impl Iterator<Item = NodeId> + '_ {
    let directives = match ast.node(ast.root) {
        Node::CompilationUnit(unit) => ast.list(unit.directives),
        _ => &[],
    };
    directives.iter().copied()
}

impl Linter<'_> {
    pub(super) fn run(&mut self) -> Result<()> {
        let root = self.ast.root;
        self.unit(root);
        self.whole_file();
        self.quotes();
        self.imported_files();
        self.library_annotations();
        self.private_types()?;
        self.public_api()?;
        let mut stack = vec![root];
        let mut visited = 0_u32;
        while let Some(node) = stack.pop() {
            visited += 1;
            if visited.is_multiple_of(NODES_PER_CHECK) {
                self.check_time()?;
            }
            self.ast
                .for_each_child(node, &mut |child| stack.push(child));
            self.documentation(node);
            self.names(node);
            self.declarations(node);
            self.statements(node);
            self.expressions(node);
            self.references(node)?;
            self.layout(node);
            self.regexp(node)?;
            self.locals(node);
            self.constructors(node)?;
            self.members(node)?;
            self.repeated_override(node)?;
            self.style(node)?;
        }
        Ok(())
    }

    pub(super) fn check_time(&self) -> Result<()> {
        match self.options.deadline {
            Some(deadline) if watched_time() >= deadline => Err(Error::TimedOut),
            _ => Ok(()),
        }
    }

    pub(super) fn is_null(&self, node: NodeId) -> bool {
        match self.ast.node(node) {
            Node::NullLiteral(_) => true,
            Node::ParenthesizedExpression(node) => self.is_null(node.expression),
            _ => false,
        }
    }

    fn unit(&mut self, root: NodeId) {
        const RULE: &str = "file_names";
        if self.is_enabled(RULE) {
            let library = self.library_of_part();
            let name = library
                .as_deref()
                .unwrap_or(self.path)
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if !is_file_name(&name) {
                self.report(
                    RULE,
                    0,
                    0,
                    format!(
                        "The file name '{name}' isn't a lower_case_with_underscores identifier."
                    ),
                );
            }
        }
        self.dangling_documentation(root);
    }

    pub(super) fn library_of_part(&self) -> Option<PathBuf> {
        let ast = self.ast;
        let part = directives(ast).find_map(|directive| match ast.node(directive) {
            Node::PartOfDirective(part) => Some(part),
            _ => None,
        })?;
        let owner = match part.uri {
            Some(uri) => Owner::Uri(ast.string_value(uri)?),
            None => Owner::Name,
        };
        self.libraries.library_of(self.path, &owner, self.settings)
    }

    fn dangling_documentation(&mut self, root: NodeId) {
        const RULE: &str = "dangling_library_doc_comments";
        const MESSAGE: &str = "Dangling library doc comment.";
        let ast = self.ast;
        let Node::CompilationUnit(unit) = ast.node(root) else {
            return;
        };
        if let Some(&first) = ast.list(unit.directives).first() {
            if matches!(
                ast.node(first),
                Node::LibraryDirective(_) | Node::PartOfDirective(_)
            ) {
                return;
            }
            if let Some(doc) = comments::of(ast, first) {
                self.report(RULE, doc.comments[0].offset, doc.comments[0].end, MESSAGE);
            }
            return;
        }
        let Some(&first) = ast.list(unit.declarations).first() else {
            for comment in ast.comments_before(unit.eof) {
                let text = ast.comment_text(comment);
                if text.starts_with("///") || comments::is_block(text) {
                    self.report(RULE, comment.offset, comment.end, MESSAGE);
                }
            }
            return;
        };
        let Some((doc, token)) = comments::attached(ast, first) else {
            return;
        };
        let has_gap = |end: u32, start: u32| ast.line(start) > ast.line(end) + 1;
        for pair in doc.comments.windows(2) {
            if has_gap(pair[0].end, pair[1].offset) {
                self.report(RULE, pair[0].offset, pair[0].end, MESSAGE);
                return;
            }
        }
        let (Some(start), Some(last)) = (doc.comments.first(), doc.comments.last()) else {
            return;
        };
        let mut end = last.end;
        let after = ast
            .comments_before(token)
            .iter()
            .filter(|comment| comment.offset > last.offset);
        for (offset, next) in after
            .map(|comment| (comment.offset, comment.end))
            .chain([(ast.token(token).offset, 0)])
        {
            if has_gap(end, offset) {
                self.report(RULE, start.offset, last.end, MESSAGE);
                return;
            }
            end = next;
        }
    }

    fn documentation(&mut self, node: NodeId) {
        let ast = self.ast;
        if let Node::FunctionDeclarationStatement(_) = ast.node(node)
            && let Some(doc) = comments::find(ast, ast.begin(node))
        {
            self.block_documentation(&doc);
        }
        let Some(doc) = comments::of(ast, node) else {
            return;
        };
        for (start, end) in comments::html_tags(&ast.source, &doc) {
            self.report(
                "unintended_html_in_doc_comment",
                start,
                end,
                "Angle brackets will be interpreted as HTML.",
            );
        }
        self.code_blocks(&doc);
        self.documented_wildcards(node, &doc);
        let is_checked = match ast.node(node) {
            Node::ImportDirective(_) | Node::ExportDirective(_) | Node::PartDirective(_) => {
                directives(ast).next() == Some(node)
            }
            Node::RegularFormalParameter(_)
            | Node::FieldFormalParameter(_)
            | Node::TypeParameter(_)
            | Node::VariableDeclarationList(_)
            | Node::ExtensionTypeDeclaration(_) => false,
            _ => true,
        };
        if is_checked {
            self.block_documentation(&doc);
        }
    }

    fn block_documentation(&mut self, doc: &comments::Doc) {
        if doc.is_block {
            self.report(
                "slash_for_doc_comments",
                doc.comments[0].offset,
                doc.comments[0].end,
                "Use the end-of-line form ('///') for doc comments.",
            );
        }
    }

    fn lower_camel_case(&mut self, rule: &'static str, token: Option<TokenId>, underscores: bool) {
        let Some(token) = token else {
            return;
        };
        let name = self.ast.lexeme(token);
        if is_lower_camel_case(name) || (underscores && is_just_underscores(name)) {
            return;
        }
        let kind = if rule == "constant_identifier_names" {
            "constant"
        } else {
            "variable"
        };
        self.report_token(
            rule,
            token,
            format!("The {kind} name '{name}' isn't a lowerCamelCase identifier."),
        );
    }

    fn upper_camel_case(&mut self, rule: &'static str, kind: &str, token: TokenId) {
        let name = self.ast.lexeme(token);
        if !is_upper_camel_case(name) {
            self.report_token(
                rule,
                token,
                format!("The {kind} name '{name}' isn't an UpperCamelCase identifier."),
            );
        }
    }

    fn local_name(&mut self, token: Option<TokenId>) {
        let Some(token) = token else {
            return;
        };
        let name = self.ast.lexeme(token);
        if name.starts_with('_') && !is_just_underscores(name) {
            self.report_token(
                "no_leading_underscores_for_local_identifiers",
                token,
                format!("The local variable '{name}' starts with an underscore."),
            );
        }
    }

    fn is_const_list(&self, list: &VariableDeclarationList) -> bool {
        list.keyword
            .is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwConst)
    }

    fn catch_name(&self, parameter: Option<NodeId>) -> Option<TokenId> {
        match self.ast.node(parameter?) {
            Node::CatchClauseParameter(parameter) => Some(parameter.name),
            _ => None,
        }
    }

    fn names(&mut self, node: NodeId) {
        const VARIABLE: &str = "non_constant_identifier_names";
        const CONSTANT: &str = "constant_identifier_names";
        let ast = self.ast;
        match ast.node(node) {
            Node::EnumConstantDeclaration(constant) => {
                self.lower_camel_case(CONSTANT, Some(constant.name), false);
            }
            Node::VariableDeclarationList(list) => {
                let rule = if self.is_const_list(list) {
                    CONSTANT
                } else {
                    VARIABLE
                };
                for name in self.variable_names(node) {
                    self.lower_camel_case(rule, Some(name), false);
                }
            }
            Node::VariableDeclarationStatement(statement) => {
                for name in self.variable_names(statement.variables) {
                    self.local_name(Some(name));
                }
            }
            Node::ForPartsWithDeclarations(parts) => {
                for name in self.variable_names(parts.variables) {
                    self.local_name(Some(name));
                }
            }
            Node::CatchClause(clause) => {
                let exception = self.catch_name(clause.exception_parameter);
                self.lower_camel_case(VARIABLE, exception, true);
                self.local_name(exception);
                let stack = self.catch_name(clause.stack_trace_parameter);
                self.lower_camel_case(VARIABLE, stack, true);
                self.local_name(stack);
            }
            Node::PrimaryConstructorDeclaration(primary) => {
                let is_extension_type = ast.parent(node).is_some_and(|parent| {
                    matches!(ast.node(parent), Node::ExtensionTypeDeclaration(_))
                });
                let name = primary.constructor_name.map(|name| ast.end(name));
                self.lower_camel_case(VARIABLE, name, !is_extension_type);
            }
            Node::ConstructorDeclaration(constructor) => {
                self.lower_camel_case(VARIABLE, constructor.name, true);
            }
            Node::DeclaredIdentifier(identifier) => {
                self.lower_camel_case(VARIABLE, Some(identifier.name), false);
                self.local_name(Some(identifier.name));
            }
            Node::DeclaredVariablePattern(pattern) => {
                let is_implicit = ast.parent(node).is_some_and(|parent| {
                    matches!(ast.node(parent), Node::PatternField(field)
                        if field.name.is_some_and(|name| {
                            matches!(ast.node(name), Node::PatternFieldName(name) if name.name.is_none())
                        }))
                });
                if !is_implicit {
                    self.lower_camel_case(CONSTANT, Some(pattern.name), false);
                    self.lower_camel_case(VARIABLE, Some(pattern.name), false);
                    self.local_name(Some(pattern.name));
                }
            }
            Node::FormalParameterList(list) => self.parameter_names(node, list.parameters),
            Node::FunctionDeclaration(function) => {
                self.lower_camel_case(VARIABLE, Some(function.name), false);
            }
            Node::FunctionDeclarationStatement(statement) => {
                if let Node::FunctionDeclaration(function) =
                    ast.node(statement.function_declaration)
                {
                    self.local_name(Some(function.name));
                }
            }
            Node::MethodDeclaration(method) if method.operator_keyword.is_none() => {
                self.lower_camel_case(VARIABLE, Some(method.name), false);
            }
            Node::RecordLiteralNamedField(field) => {
                self.lower_camel_case(VARIABLE, Some(field.name), false);
            }
            Node::RecordTypeAnnotationPositionalField(field) => {
                self.lower_camel_case(VARIABLE, field.name, false);
            }
            Node::RecordTypeAnnotationNamedField(field) => {
                self.lower_camel_case(VARIABLE, Some(field.name), false);
            }
            Node::ClassDeclaration(class) => self.type_name(class.name_part),
            Node::EnumDeclaration(declaration) => self.type_name(declaration.name_part),
            Node::ExtensionTypeDeclaration(declaration) => self.type_name(declaration.name_part),
            Node::ClassTypeAlias(alias) => {
                self.upper_camel_case("camel_case_types", "type", alias.name);
            }
            Node::FunctionTypeAlias(alias) => {
                self.upper_camel_case("camel_case_types", "type", alias.name);
                self.report_token(
                    "prefer_generic_function_type_aliases",
                    alias.name,
                    "Use the generic function type syntax in 'typedef's.",
                );
            }
            Node::MixinDeclaration(mixin) => {
                self.upper_camel_case("camel_case_types", "type", mixin.name);
            }
            Node::GenericTypeAlias(alias) => {
                self.upper_camel_case("camel_case_types", "type", alias.name);
            }
            Node::ExtensionDeclaration(extension) => {
                if let Some(name) = extension.name {
                    self.upper_camel_case("camel_case_extensions", "extension", name);
                }
            }
            Node::ImportDirective(import) => {
                if let Some(prefix) = import.prefix {
                    self.prefix(prefix);
                }
            }
            _ => {}
        }
    }

    fn type_name(&mut self, name_part: NodeId) {
        let name = match self.ast.node(name_part) {
            Node::NameWithTypeParameters(part) => part.type_name,
            Node::PrimaryConstructorDeclaration(part) => part.type_name,
            _ => return,
        };
        self.upper_camel_case("camel_case_types", "type", name);
    }

    fn prefix(&mut self, prefix: NodeId) {
        let name = self.ast.text(prefix);
        if name == "_" && self.language_version >= WILDCARDS {
            return;
        }
        if !is_library_prefix(name) {
            self.report_node(
                "library_prefixes",
                prefix,
                format!("The prefix '{name}' isn't a lower_case_with_underscores identifier."),
            );
        }
        if name.starts_with('_') {
            self.report_node(
                "no_leading_underscores_for_library_prefixes",
                prefix,
                format!("The library prefix '{name}' starts with an underscore."),
            );
        }
    }

    fn parameter_names(&mut self, list: NodeId, parameters: NodeList) {
        let ast = self.ast;
        let mut is_local = !ast
            .parent(list)
            .and_then(|parent| ast.parent(parent))
            .is_some_and(|owner| matches!(ast.node(owner), Node::ExtensionTypeDeclaration(_)));
        for &parameter in ast.list(parameters) {
            match ast.node(parameter) {
                Node::RegularFormalParameter(node) => {
                    self.lower_camel_case("non_constant_identifier_names", node.name, true);
                    is_local = is_local && !self.is_declaring(parameter);
                    if is_local && !node.kind.is_named() {
                        self.local_name(node.name);
                    }
                }
                Node::SuperFormalParameter(node) => {
                    is_local = false;
                    self.lower_camel_case("non_constant_identifier_names", Some(node.name), true);
                }
                _ => is_local = false,
            }
        }
    }
}
