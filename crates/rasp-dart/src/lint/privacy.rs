use super::Linter;
use super::libraries::PrivateType;
use super::references::is_private;
use super::rules::directives;
use super::scope::Declaration;
use super::types::{Formal, MOST_ALIASES, Type};
use crate::Result;
use crate::ast::{Node, NodeId, NodeList};
use crate::token::TokenId;

impl Linter<'_> {
    pub(super) fn private_types(&mut self) -> Result<()> {
        if !self.is_enabled("library_private_types_in_public_api") {
            return Ok(());
        }
        let ast = self.ast;
        let Node::CompilationUnit(unit) = ast.node(ast.root) else {
            return Ok(());
        };
        for &declaration in ast.list(unit.declarations) {
            self.check_time()?;
            self.public_declaration(declaration);
        }
        Ok(())
    }

    fn is_private_token(&self, token: TokenId) -> bool {
        is_private(self.ast.lexeme(token))
    }

    pub(super) fn has_parts(&self) -> bool {
        directives(self.ast).any(|directive| {
            matches!(
                self.ast.node(directive),
                Node::PartDirective(_) | Node::PartOfDirective(_)
            )
        })
    }

    fn is_in_library(&self, name: &str) -> bool {
        self.has_parts() || self.top_level(name).is_some()
    }

    fn is_type_parameter(&self, node: NodeId, name: &str) -> bool {
        matches!(
            self.resolve(node, name),
            Some(Declaration::TypeParameter(_))
        )
    }

    fn is_in_enum(&self, member: NodeId) -> bool {
        let ast = self.ast;
        let owner = ast.parent(member).and_then(|body| ast.parent(body));
        owner.is_some_and(|owner| matches!(ast.node(owner), Node::EnumDeclaration(_)))
    }

    fn is_in_closed_class(&self, member: NodeId) -> bool {
        let ast = self.ast;
        let owner = ast.parent(member).and_then(|body| ast.parent(body));
        owner.is_some_and(|owner| {
            matches!(ast.node(owner), Node::ClassDeclaration(class)
                if class.sealed_keyword.is_some()
                    || class.abstract_keyword.is_some()
                        && (class.final_keyword.is_some() || class.interface_keyword.is_some()))
        })
    }

    fn is_in_internal_type(&self, member: NodeId) -> bool {
        const INTERNAL: &str = "internal";
        let ast = self.ast;
        let owner = ast.parent(member).and_then(|body| ast.parent(body));
        owner.is_some_and(|owner| {
            ast.list(ast.metadata(owner)).iter().any(|&annotation| {
                let Node::Annotation(annotation) = ast.node(annotation) else {
                    return false;
                };
                match ast.node(annotation.name) {
                    Node::PrefixedIdentifier(name) => ast.text(name.identifier) == INTERNAL,
                    _ => {
                        ast.text(annotation.name) == INTERNAL && self.top_level(INTERNAL).is_none()
                    }
                }
            })
        })
    }

    fn public_members(&mut self, members: NodeList) {
        for &member in self.ast.list(members) {
            self.public_declaration(member);
        }
    }

    fn public_body(&mut self, body: NodeId) {
        match self.ast.node(body) {
            Node::BlockClassBody(body) => self.public_members(body.members),
            Node::BlockEnumBody(body) => self.public_members(body.members),
            _ => {}
        }
    }

    fn public_name_part(&mut self, node: NodeId) -> bool {
        match self.ast.node(node) {
            Node::NameWithTypeParameters(part) => {
                if self.is_private_token(part.type_name) {
                    return false;
                }
                self.public_type_parameters(part.type_parameters);
            }
            Node::PrimaryConstructorDeclaration(part) => {
                if self.is_private_token(part.type_name) {
                    return false;
                }
                self.public_type_parameters(part.type_parameters);
                let is_private = match self.ast.parent(node).map(|owner| self.ast.node(owner)) {
                    Some(Node::EnumDeclaration(_)) => true,
                    Some(Node::ExtensionTypeDeclaration(_)) => self
                        .parameters(Some(part.formal_parameters))
                        .iter()
                        .any(|field| self.is_private_token(field.name)),
                    _ => part.constructor_name.is_some_and(|name| {
                        matches!(self.ast.node(name), Node::PrimaryConstructorName(name)
                            if self.is_private_token(name.name))
                    }),
                };
                if !is_private {
                    self.public_parameters(Some(part.formal_parameters));
                }
            }
            _ => {}
        }
        true
    }

    fn public_declaration(&mut self, node: NodeId) {
        let ast = self.ast;
        match ast.node(node) {
            Node::ClassDeclaration(class) => {
                if self.public_name_part(class.name_part) {
                    self.public_body(class.body);
                }
            }
            Node::EnumDeclaration(declaration) => {
                if self.public_name_part(declaration.name_part) {
                    self.public_body(declaration.body);
                }
            }
            Node::ExtensionTypeDeclaration(declaration) => {
                if self.public_name_part(declaration.name_part) {
                    self.public_body(declaration.body);
                }
            }
            Node::ClassTypeAlias(alias) if !self.is_private_token(alias.name) => {
                self.public_type_parameters(alias.type_parameters);
            }
            Node::MixinDeclaration(mixin) if !self.is_private_token(mixin.name) => {
                self.public_type_parameters(mixin.type_parameters);
                if let Some(Node::MixinOnClause(clause)) = mixin.on_clause.map(|id| ast.node(id)) {
                    for &constraint in ast.list(clause.superclass_constraints) {
                        self.public_type(Some(constraint));
                    }
                }
                self.public_body(mixin.body);
            }
            Node::ExtensionDeclaration(extension)
                if extension
                    .name
                    .is_some_and(|name| !self.is_private_token(name)) =>
            {
                self.public_type_parameters(extension.type_parameters);
                if let Some(Node::ExtensionOnClause(clause)) =
                    extension.on_clause.map(|id| ast.node(id))
                {
                    self.public_type(Some(clause.extended_type));
                }
                self.public_body(extension.body);
            }
            Node::FunctionDeclaration(function) if !self.is_private_token(function.name) => {
                self.public_type(function.return_type);
                if let Node::FunctionExpression(expression) = ast.node(function.function_expression)
                {
                    self.public_type_parameters(expression.type_parameters);
                    self.public_parameters(expression.parameters);
                }
            }
            Node::FunctionTypeAlias(alias) if !self.is_private_token(alias.name) => {
                self.public_type(alias.return_type);
                self.public_type_parameters(alias.type_parameters);
                self.public_parameters(Some(alias.parameters));
            }
            Node::GenericTypeAlias(alias) if !self.is_private_token(alias.name) => {
                self.public_type_parameters(alias.type_parameters);
                if let Node::GenericFunctionType(_) = ast.node(alias.ty) {
                    self.public_type(Some(alias.ty));
                }
            }
            Node::TopLevelVariableDeclaration(declaration) => {
                self.public_variables(declaration.variables);
            }
            Node::FieldDeclaration(declaration) => self.public_variables(declaration.fields),
            Node::MethodDeclaration(method) if !self.is_private_token(method.name) => {
                self.public_type(method.return_type);
                self.public_type_parameters(method.type_parameters);
                self.public_parameters(method.parameters);
            }
            Node::ConstructorDeclaration(_)
                if self.is_in_enum(node)
                    || self.is_in_closed_class(node)
                    || self.is_in_internal_type(node) => {}
            Node::ConstructorDeclaration(constructor)
                if !constructor
                    .name
                    .is_some_and(|name| self.is_private_token(name)) =>
            {
                self.public_parameters(Some(constructor.parameters));
            }
            _ => {}
        }
    }

    fn public_variables(&mut self, list: NodeId) {
        let is_public = self
            .variable_names(list)
            .into_iter()
            .any(|name| !self.is_private_token(name));
        if is_public && let Node::VariableDeclarationList(list) = self.ast.node(list) {
            self.public_type(list.ty);
        }
    }

    fn public_type(&mut self, ty: Option<NodeId>) {
        let ast = self.ast;
        let Some(ty) = ty else {
            return;
        };
        match ast.node(ty) {
            Node::NamedType(named) => {
                let name = ast.lexeme(named.name);
                let is_private = is_private(name)
                    && (self.is_in_library(name) || self.is_type_parameter(ty, name));
                if is_private {
                    self.report_token(
                        "library_private_types_in_public_api",
                        named.name,
                        "Invalid use of a private type in a public API.",
                    );
                }
                if let Some(Node::TypeArgumentList(arguments)) =
                    named.type_arguments.map(|id| ast.node(id))
                {
                    for &argument in ast.list(arguments.arguments) {
                        self.public_type(Some(argument));
                    }
                }
            }
            Node::GenericFunctionType(function) => {
                self.public_type(function.return_type);
                self.public_type_parameters(function.type_parameters);
                self.public_parameters(Some(function.parameters));
            }
            _ => {}
        }
    }

    fn public_type_parameters(&mut self, list: Option<NodeId>) {
        let ast = self.ast;
        let Some(Node::TypeParameterList(list)) = list.map(|id| ast.node(id)) else {
            return;
        };
        for &parameter in ast.list(list.type_parameters) {
            if let Node::TypeParameter(parameter) = ast.node(parameter) {
                self.public_type(parameter.bound);
            }
        }
    }

    fn public_parameters(&mut self, list: Option<NodeId>) {
        let ast = self.ast;
        let Some(Node::FormalParameterList(list)) = list.map(|id| ast.node(id)) else {
            return;
        };
        for &parameter in ast.list(list.parameters) {
            self.public_parameter(parameter);
        }
    }

    fn public_parameter(&mut self, node: NodeId) {
        let ast = self.ast;
        let (name, ty, suffix, kind) = match ast.node(node) {
            Node::RegularFormalParameter(parameter) => (
                parameter.name,
                parameter.ty,
                parameter.function_typed_suffix,
                parameter.kind,
            ),
            Node::FieldFormalParameter(parameter) => (
                Some(parameter.name),
                parameter.ty,
                parameter.function_typed_suffix,
                parameter.kind,
            ),
            Node::SuperFormalParameter(parameter) => (
                Some(parameter.name),
                parameter.ty,
                parameter.function_typed_suffix,
                parameter.kind,
            ),
            _ => return,
        };
        if kind.is_named() && name.is_some_and(|name| self.is_private_token(name)) {
            return;
        }
        self.public_type(ty);
        if let Some(Node::FunctionTypedFormalParameterSuffix(suffix)) =
            suffix.map(|id| ast.node(id))
        {
            self.public_type_parameters(suffix.type_parameters);
            self.public_parameters(Some(suffix.formal_parameters));
            return;
        }
        if let Some(name) = name.filter(|_| ty.is_none()) {
            const RULE: &str = "library_private_types_in_public_api";
            let is_private = match self.formal(node) {
                Formal::Known(Type::Written(ty)) => self.is_private_class(ty),
                Formal::Known(Type::Core(_)) | Formal::Public | Formal::Elsewhere => Some(false),
                Formal::Unknown => None,
            };
            match is_private {
                Some(true) => {
                    self.report_token(RULE, name, "Invalid use of a private type in a public API.")
                }
                Some(false) => {}
                None => self.is_uncertain(RULE, node),
            }
        }
    }

    fn is_private_class(&self, ty: NodeId) -> Option<bool> {
        let Node::NamedType(named) = self.ast.node(ty) else {
            return Some(false);
        };
        let mut name = self.ast.lexeme(named.name).to_owned();
        if self.is_type_parameter(ty, &name) {
            return Some(false);
        }
        for _ in 0..MOST_ALIASES {
            if !is_private(&name) {
                return Some(false);
            }
            name = match self.private_type(&name)? {
                PrivateType::Alias(Some(aliased)) => aliased,
                PrivateType::Alias(None) => return Some(false),
                PrivateType::Class => return Some(true),
                PrivateType::Argument => return None,
            };
        }
        Some(false)
    }

    fn private_type(&self, name: &str) -> Option<PrivateType> {
        let ast = self.ast;
        let Some(declaration) = self.top_level(name) else {
            return self.libraries.private_type(self.path, name, self.settings);
        };
        Some(match ast.node(declaration) {
            Node::GenericTypeAlias(alias) => match ast.node(alias.ty) {
                Node::NamedType(aliased) => {
                    let aliased = ast.lexeme(aliased.name);
                    if self.is_type_parameter(alias.ty, aliased) {
                        PrivateType::Argument
                    } else {
                        PrivateType::Alias(Some(aliased.to_owned()))
                    }
                }
                _ => PrivateType::Alias(None),
            },
            Node::FunctionTypeAlias(_) => PrivateType::Alias(None),
            _ => PrivateType::Class,
        })
    }
}
