use super::types::{Formal, Type};
use super::{Linter, comments};
use crate::ast::{Node, NodeId, VariableDeclarationList};
use crate::options::Version;
use crate::token::TokenKind;

const UNNAMED_LIBRARIES: Version = Version::new(2, 19);

impl Linter<'_> {
    pub(super) fn declarations(&mut self, node: NodeId) {
        let ast = self.ast;
        match ast.node(node) {
            Node::LibraryDirective(library) => {
                if let Some(name) = library.name
                    && self.language_version >= UNNAMED_LIBRARIES
                {
                    self.report_node(
                        "unnecessary_library_name",
                        name,
                        "Library names are not necessary.",
                    );
                }
            }
            Node::PartOfDirective(part) if part.library_name.is_some() => self.report(
                "use_string_in_part_of_directives",
                comments::of(ast, node)
                    .and_then(|doc| Some(doc.comments.first()?.offset))
                    .map_or(ast.offset(node), |doc| doc.min(ast.offset(node))),
                ast.end_offset(node),
                "The part-of directive uses a library name.",
            ),
            Node::ImportDirective(import) => {
                let uri = ast.string_value(import.uri).unwrap_or_default();
                let path = uri.split(['?', '#']).next().unwrap_or_default();
                let is_relative = !path.split('/').next().unwrap_or_default().contains(':');
                if is_relative && path.contains("/lib/") {
                    self.report_node(
                        "avoid_relative_lib_imports",
                        import.uri,
                        "Can't use a relative path to import a library in 'lib'.",
                    );
                }
            }
            Node::VariableDeclarationList(list) => self.variables(node, list),
            Node::FormalParameterList(list) => {
                for &parameter in ast.list(list.parameters) {
                    self.parameter(parameter);
                }
            }
            Node::ConstructorDeclaration(constructor) => {
                if let Some(name) = constructor.name
                    && ast.lexeme(name) == "new"
                {
                    self.report_token(
                        "unnecessary_constructor_name",
                        name,
                        "Unnecessary '.new' constructor name.",
                    );
                }
                if constructor.factory_keyword.is_none() {
                    self.empty_constructor(constructor.body);
                }
            }
            Node::PrimaryConstructorBody(constructor) => self.empty_constructor(constructor.body),
            Node::FunctionDeclaration(function) => {
                self.setter(function.property_keyword, function.return_type);
            }
            Node::MethodDeclaration(method) => {
                self.setter(method.property_keyword, method.return_type);
            }
            Node::TypeParameterList(_) => self.shadowing(node),
            Node::Annotation(annotation)
                if annotation.arguments.is_none() && ast.text(annotation.name) == "deprecated" =>
            {
                self.report_node(
                    "provide_deprecation_message",
                    node,
                    "Missing a deprecation message.",
                );
            }
            _ => {}
        }
    }

    fn empty_constructor(&mut self, body: NodeId) {
        let ast = self.ast;
        if let Node::BlockFunctionBody(body) = ast.node(body)
            && let Node::Block(block) = ast.node(body.block)
            && block.statements.is_empty()
            && !ast.has_comments_before(block.right_bracket)
        {
            self.report_node(
                "empty_constructor_bodies",
                body.block,
                "Empty constructor bodies should be written using a ';' rather than '{}'.",
            );
        }
    }

    fn setter(&mut self, keyword: Option<crate::token::TokenId>, return_type: Option<NodeId>) {
        if let (Some(keyword), Some(return_type)) = (keyword, return_type)
            && self.ast.kind(keyword) == TokenKind::KwSet
        {
            self.report_node(
                "avoid_return_types_on_setters",
                return_type,
                "Unnecessary return type on a setter.",
            );
        }
    }

    fn null_initializer(&mut self, formal: Formal, node: NodeId) {
        const RULE: &str = "avoid_init_to_null";
        let takes_null = match formal {
            Formal::Known(ty) => self.takes_null(ty),
            Formal::Public => Some(false),
            Formal::Elsewhere | Formal::Unknown => None,
        };
        match takes_null {
            Some(true) => self.report_node(RULE, node, "Redundant initialization to 'null'."),
            Some(false) => {}
            None => self.is_uncertain(RULE, node),
        }
    }

    fn variables(&mut self, node: NodeId, list: &VariableDeclarationList) {
        let ast = self.ast;
        let keyword = list.keyword.map(|keyword| ast.kind(keyword));
        let parent = ast.parent(node).map(|parent| *ast.node(parent));
        let is_field = matches!(parent, Some(Node::FieldDeclaration(_)));
        let is_static = match parent {
            Some(Node::FieldDeclaration(field)) => field.static_keyword.is_some(),
            Some(Node::TopLevelVariableDeclaration(_)) => true,
            _ => false,
        };
        let variables = ast.list(list.variables);
        let is_initialized = |&variable: &NodeId| matches!(ast.node(variable), Node::VariableDeclaration(node) if node.initializer.is_some());
        if is_static
            && let Some(late) = list.late_keyword
            && variables.iter().all(is_initialized)
        {
            self.report_token("unnecessary_late", late, "Unnecessary 'late' modifier.");
        }
        for &variable in variables {
            let Node::VariableDeclaration(declaration) = ast.node(variable) else {
                continue;
            };
            let Some(initializer) = declaration.initializer else {
                if list.ty.is_none() {
                    let kind = if is_field { "field" } else { "variable" };
                    self.report_node(
                        "prefer_typing_uninitialized_variables",
                        variable,
                        format!("An uninitialized {kind} should have an explicit type annotation."),
                    );
                }
                continue;
            };
            let is_mutable = !matches!(keyword, Some(TokenKind::KwConst | TokenKind::KwFinal));
            if is_mutable && self.is_null(initializer) {
                let ty = list.ty.map_or(Type::DYNAMIC, Type::Written);
                self.null_initializer(Formal::Known(ty), variable);
            }
        }
    }

    fn parameter(&mut self, parameter: NodeId) {
        let ast = self.ast;
        let (name, suffix, default, ty) = match ast.node(parameter) {
            Node::RegularFormalParameter(node) => (
                node.name,
                node.function_typed_suffix,
                node.default_clause,
                node.ty,
            ),
            Node::FieldFormalParameter(node) => (
                Some(node.name),
                node.function_typed_suffix,
                node.default_clause,
                node.ty,
            ),
            Node::SuperFormalParameter(node) => {
                let suffix = node.function_typed_suffix;
                (Some(node.name), suffix, node.default_clause, None)
            }
            _ => return,
        };
        if suffix.is_some()
            && let Some(name) = name
        {
            self.report_node(
                "use_function_type_syntax_for_parameters",
                parameter,
                format!(
                    "Use the generic function type syntax to declare the parameter '{}'.",
                    ast.lexeme(name)
                ),
            );
        }
        let Some(Node::FormalParameterDefaultClause(default)) = default.map(|id| ast.node(id))
        else {
            return;
        };
        if !self.is_null(default.value) {
            return;
        }
        let suffix = suffix.map(|suffix| ast.node(suffix));
        let formal = match (ast.node(parameter), suffix, ty) {
            (Node::SuperFormalParameter(_), _, _) => Formal::Unknown,
            (_, Some(Node::FunctionTypedFormalParameterSuffix(suffix)), _) => {
                if suffix.question.is_some() {
                    Formal::Known(Type::DYNAMIC)
                } else {
                    Formal::Public
                }
            }
            (Node::FieldFormalParameter(_), _, None) => self.formal(parameter),
            _ => Formal::Known(ty.map_or(Type::DYNAMIC, Type::Written)),
        };
        self.null_initializer(formal, parameter);
    }

    fn type_parameters(&self, node: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        match ast.node(node) {
            Node::ClassDeclaration(node) => self.type_parameters(node.name_part),
            Node::EnumDeclaration(node) => self.type_parameters(node.name_part),
            Node::ExtensionTypeDeclaration(node) => self.type_parameters(node.name_part),
            Node::NameWithTypeParameters(node) => node.type_parameters,
            Node::PrimaryConstructorDeclaration(node) => node.type_parameters,
            Node::ExtensionDeclaration(node) => node.type_parameters,
            Node::MixinDeclaration(node) => node.type_parameters,
            Node::MethodDeclaration(node) => node.type_parameters,
            Node::FunctionExpression(node) => node.type_parameters,
            Node::GenericFunctionType(node) => node.type_parameters,
            Node::FunctionTypedFormalParameterSuffix(node) => node.type_parameters,
            Node::GenericTypeAlias(node) => node.type_parameters,
            Node::FunctionTypeAlias(node) => node.type_parameters,
            Node::ClassTypeAlias(node) => node.type_parameters,
            _ => None,
        }
    }

    fn shadowing(&mut self, node: NodeId) {
        let ast = self.ast;
        let Some(owner) = ast.parent(node) else {
            return;
        };
        if let Node::MethodDeclaration(method) = ast.node(owner)
            && method
                .modifier_keyword
                .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwStatic)
        {
            return;
        }
        let mut next = ast.parent(owner);
        while let Some(ancestor) = next {
            let kind = match ast.node(ancestor) {
                Node::ClassDeclaration(_) | Node::ClassTypeAlias(_) => "class",
                Node::EnumDeclaration(_) => "enum",
                Node::ExtensionDeclaration(_) => "extension",
                Node::ExtensionTypeDeclaration(_) => "extension type",
                Node::MixinDeclaration(_) => "mixin",
                Node::MethodDeclaration(_) => "method",
                Node::FunctionExpression(_)
                | Node::GenericFunctionType(_)
                | Node::FunctionTypedFormalParameterSuffix(_) => "function",
                Node::GenericTypeAlias(_) | Node::FunctionTypeAlias(_) => "typedef",
                _ => "",
            };
            if !kind.is_empty() && self.type_parameters(ancestor) != Some(node) {
                self.shadowed(node, self.type_parameters(ancestor), kind);
            }
            next = ast.parent(ancestor);
        }
    }

    fn type_parameter_names(&self, parameters: Option<NodeId>) -> Vec<(NodeId, &str)> {
        let ast = self.ast;
        let Some(Node::TypeParameterList(list)) = parameters.map(|list| ast.node(list)) else {
            return Vec::new();
        };
        ast.list(list.type_parameters)
            .iter()
            .filter_map(|&parameter| match ast.node(parameter) {
                Node::TypeParameter(node) => Some((parameter, ast.lexeme(node.name))),
                _ => None,
            })
            .collect()
    }

    fn shadowed(&mut self, inner: NodeId, outer: Option<NodeId>, kind: &str) {
        let outer = self.type_parameter_names(outer);
        let found: Vec<_> = self
            .type_parameter_names(Some(inner))
            .into_iter()
            .filter(|(_, name)| outer.iter().any(|(_, other)| other == name))
            .map(|(parameter, name)| {
                let message = format!(
                    "The type parameter '{name}' shadows a type parameter from the enclosing {kind}."
                );
                (parameter, message)
            })
            .collect();
        for (parameter, message) in found {
            self.report_node("avoid_shadowing_type_parameters", parameter, message);
        }
    }
}
