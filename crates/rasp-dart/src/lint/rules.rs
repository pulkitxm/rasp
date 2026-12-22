use std::path::{Path, PathBuf};
use std::time::Instant;

use super::names::{
    is_file_name, is_just_underscores, is_library_prefix, is_lower_camel_case, is_upper_camel_case,
};
use super::references::WILDCARDS;
use super::{Linter, comments};
use crate::ast::{Ast, Node, NodeId, NodeList, VariableDeclarationList};
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result, parse};

const NODES_PER_CHECK: u32 = 256;

pub const RULES: &[&str] = &[
    "avoid_empty_else",
    "avoid_init_to_null",
    "avoid_print",
    "avoid_relative_lib_imports",
    "avoid_return_types_on_setters",
    "avoid_shadowing_type_parameters",
    "avoid_single_cascade_in_expression_statements",
    "camel_case_extensions",
    "camel_case_types",
    "constant_identifier_names",
    "control_flow_in_finally",
    "curly_braces_in_flow_control_structures",
    "dangling_library_doc_comments",
    "empty_catches",
    "empty_constructor_bodies",
    "empty_statements",
    "file_names",
    "hash_and_equals",
    "library_prefixes",
    "library_private_types_in_public_api",
    "no_leading_underscores_for_library_prefixes",
    "no_leading_underscores_for_local_identifiers",
    "no_wildcard_variable_uses",
    "non_constant_identifier_names",
    "prefer_adjacent_string_concatenation",
    "prefer_conditional_assignment",
    "prefer_for_elements_to_map_fromiterable",
    "prefer_function_declarations_over_variables",
    "prefer_generic_function_type_aliases",
    "prefer_if_null_operators",
    "prefer_initializing_formals",
    "prefer_inlined_adds",
    "prefer_is_not_operator",
    "prefer_spread_collections",
    "prefer_typing_uninitialized_variables",
    "provide_deprecation_message",
    "recursive_getters",
    "slash_for_doc_comments",
    "type_init_formals",
    "unintended_html_in_doc_comment",
    "unnecessary_brace_in_string_interps",
    "unnecessary_const",
    "unnecessary_constructor_name",
    "unnecessary_getters_setters",
    "unnecessary_late",
    "unnecessary_library_name",
    "unnecessary_new",
    "unnecessary_null_in_if_null_operators",
    "unnecessary_string_escapes",
    "unnecessary_this",
    "unnecessary_underscores",
    "use_function_type_syntax_for_parameters",
    "use_null_aware_elements",
    "use_rethrow_when_possible",
    "use_string_in_part_of_directives",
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
        self.private_types();
        let mut stack = vec![root];
        let mut visited = 0_u32;
        while let Some(node) = stack.pop() {
            visited += 1;
            if visited.is_multiple_of(NODES_PER_CHECK)
                && self
                    .options
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Err(Error::TimedOut);
            }
            self.ast
                .for_each_child(node, &mut |child| stack.push(child));
            self.documentation(node);
            self.names(node);
            self.declarations(node);
            self.statements(node);
            self.expressions(node);
            self.references(node);
        }
        Ok(())
    }

    pub(super) fn is_null(&self, node: NodeId) -> bool {
        match self.ast.node(node) {
            Node::NullLiteral(_) => true,
            Node::ParenthesizedExpression(node) => self.is_null(node.expression),
            _ => false,
        }
    }

    fn unit(&mut self, root: NodeId) {
        let library = self.library_of_part();
        let name = library
            .as_deref()
            .unwrap_or(self.path)
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        if !is_file_name(&name) {
            self.report(
                "file_names",
                0,
                0,
                format!("The file name '{name}' isn't a lower_case_with_underscores identifier."),
            );
        }
        self.dangling_documentation(root);
    }

    fn library_of_part(&self) -> Option<PathBuf> {
        let ast = self.ast;
        let part = directives(ast).find_map(|directive| match ast.node(directive) {
            Node::PartOfDirective(part) => Some(part),
            _ => None,
        })?;
        let path = self.path.canonicalize().ok()?;
        if let Some(uri) = part.uri {
            let library = path.parent()?.join(ast.string_value(uri)?);
            return library.is_file().then_some(library);
        }
        let name = path.file_name()?.to_str()?;
        for folder in path.ancestors().skip(1) {
            let library = std::fs::read_dir(folder)
                .ok()?
                .flatten()
                .map(|entry| entry.path())
                .filter(|file| {
                    file.extension()
                        .is_some_and(|extension| extension == "dart")
                })
                .find(|file| self.is_library_with_part(file, name, &path));
            if library.is_some() || folder.join("pubspec.yaml").is_file() {
                return library;
            }
        }
        None
    }

    fn is_library_with_part(&self, file: &Path, name: &str, part: &Path) -> bool {
        let Ok(source) = std::fs::read_to_string(file) else {
            return false;
        };
        if !source.contains(name) {
            return false;
        }
        let Ok(ast) = parse(&source, self.options) else {
            return false;
        };
        directives(&ast).any(|directive| match ast.node(directive) {
            Node::PartDirective(directive) => ast
                .string_value(directive.uri)
                .and_then(|uri| file.with_file_name(uri).canonicalize().ok())
                .is_some_and(|found| found == part),
            _ => false,
        })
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
        self.block_documentation(&doc);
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

    pub(super) fn variable_names(&self, list: NodeId) -> Vec<TokenId> {
        let Node::VariableDeclarationList(list) = self.ast.node(list) else {
            return Vec::new();
        };
        self.ast
            .list(list.variables)
            .iter()
            .filter_map(|&variable| match self.ast.node(variable) {
                Node::VariableDeclaration(variable) => Some(variable.name),
                _ => None,
            })
            .collect()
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
                self.local_name(self.catch_name(clause.stack_trace_parameter));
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
        let mut is_local = !ast.parent(list).is_some_and(|parent| {
            matches!(ast.node(parent), Node::PrimaryConstructorDeclaration(_))
        });
        for &parameter in ast.list(parameters) {
            match ast.node(parameter) {
                Node::RegularFormalParameter(node) => {
                    self.lower_camel_case("non_constant_identifier_names", node.name, true);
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
