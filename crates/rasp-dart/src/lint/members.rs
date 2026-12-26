use super::Linter;
use super::inheritance::{Inherited, Kind};
use super::initializers::CONST_FIELDS;
use super::libraries::Answer;
use super::references::is_private;
use super::scope;
use super::{bool_parameters, deprecations, null_types};
use crate::Result;
use crate::ast::{Node, NodeId, NodeList};
use crate::token::TokenKind;

const ONE_MEMBER: &str = "one_member_abstracts";
const SETTERS: &str = "avoid_setters_without_getters";
const TYPEDEFS: &str = "avoid_private_typedef_functions";

impl Linter<'_> {
    pub(super) fn members(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        match ast.node(node) {
            Node::CompilationUnit(unit) if self.is_enabled(TYPEDEFS) => {
                self.private_typedefs(unit.declarations);
            }
            Node::ClassDeclaration(_)
            | Node::EnumDeclaration(_)
            | Node::ExtensionTypeDeclaration(_) => {
                if self.is_enabled(SETTERS) {
                    self.setters(node)?;
                }
                if self.is_enabled(ONE_MEMBER) {
                    self.one_member(node);
                }
            }
            Node::ConstructorDeclaration(constructor) => {
                self.deprecated_constructor(node, node);
                self.constructor_asserts(node, constructor.body);
                if constructor.augment_keyword.is_none() {
                    let name = constructor.name.map(|name| ast.lexeme(name));
                    self.constructor_parameters(node, constructor.parameters, name);
                }
            }
            Node::PrimaryConstructorDeclaration(primary) => {
                if let Some(owner) = ast.parent(node) {
                    self.deprecated_constructor(owner, node);
                }
                let name = match primary.constructor_name.map(|name| ast.node(name)) {
                    Some(Node::PrimaryConstructorName(name)) => Some(ast.lexeme(name.name)),
                    _ => None,
                };
                self.constructor_parameters(node, primary.formal_parameters, name);
            }
            Node::PrimaryConstructorBody(primary) => self.constructor_asserts(node, primary.body),
            Node::FieldFormalParameter(formal) if self.is_enabled(deprecations::RULE) => {
                self.deprecated_field(node, formal.name);
            }
            Node::FieldDeclaration(field) => {
                if field.augment_keyword.is_none() {
                    self.untyped_variables(field.fields);
                }
                if self.is_enabled(CONST_FIELDS)
                    && field.augment_keyword.is_none()
                    && field.static_keyword.is_none()
                {
                    self.constant_fields(node, field.fields);
                }
            }
            Node::TopLevelVariableDeclaration(declaration)
                if declaration.augment_keyword.is_none() =>
            {
                self.untyped_variables(declaration.variables);
            }
            Node::ConstructorFieldInitializer(initializer) if self.is_enabled(CONST_FIELDS) => {
                self.constant_initializer(node, initializer.expression);
            }
            Node::FunctionDeclaration(_) => self.function(node)?,
            Node::FunctionTypeAlias(alias) => {
                if alias.return_type.is_none() {
                    self.return_type("function", alias.name);
                }
                if !is_private(ast.lexeme(alias.name)) {
                    if alias.return_type.is_none() {
                        self.unannotated(alias.name);
                    } else {
                        self.untyped_parameters(alias.parameters);
                    }
                }
            }
            Node::MethodDeclaration(method) => self.method(node, method)?,
            Node::GenericFunctionType(function) if self.is_enabled(bool_parameters::RULE) => {
                self.function_type(node, function.parameters)?;
            }
            Node::NamedType(named)
                if self.is_enabled(null_types::RULE) && self.is_null_type(node, named) =>
            {
                self.null_type(node, named.name)?;
            }
            Node::AsExpression(cast) => self.cast_in_equals(node, cast.expression),
            _ => {}
        }
        Ok(())
    }

    fn constructor_parameters(&mut self, node: NodeId, list: NodeId, name: Option<&str>) {
        let ast = self.ast;
        if name.is_some_and(is_private) {
            return;
        }
        if self.is_enabled(bool_parameters::RULE)
            && let Some(found) = self.second_bool(list)
        {
            self.bool_parameter(&found);
        }
        let owner = match ast.node(node) {
            Node::PrimaryConstructorDeclaration(_) => ast.parent(node),
            _ => self.owner(node),
        };
        let is_public = owner.is_some_and(|owner| {
            !matches!(ast.node(owner), Node::EnumDeclaration(_))
                && self
                    .type_name_of(owner)
                    .is_some_and(|name| !is_private(ast.lexeme(name)))
        });
        if is_public {
            self.untyped_parameters(list);
        }
    }

    fn private_typedefs(&mut self, declarations: NodeList) {
        let ast = self.ast;
        let mut names = std::collections::HashMap::new();
        for &declaration in ast.list(declarations) {
            let name = match ast.node(declaration) {
                Node::FunctionTypeAlias(alias) => alias.name,
                Node::GenericTypeAlias(alias)
                    if alias.type_parameters.is_none()
                        && matches!(ast.node(alias.ty), Node::GenericFunctionType(_)) =>
                {
                    alias.name
                }
                _ => continue,
            };
            if is_private(ast.lexeme(name)) {
                _ = names.insert(ast.lexeme(name), (name, 0));
            }
        }
        if names.is_empty() {
            return;
        }
        scope::walk(ast, ast.root, &mut |node| {
            if let Node::NamedType(named) = ast.node(node)
                && let Some((_, count)) = names.get_mut(ast.lexeme(named.name))
            {
                *count += 1;
            }
        });
        for (name, count) in names.into_values() {
            if count > 1 {
                continue;
            }
            if self.has_parts() {
                self.mark_uncertain_token(TYPEDEFS, name);
            } else {
                self.report_token(
                    TYPEDEFS,
                    name,
                    "The typedef is unnecessary because it is only used in one place.",
                );
            }
        }
    }

    fn one_member(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::ClassDeclaration(class) = ast.node(node) else {
            return;
        };
        if class.abstract_keyword.is_none()
            || class.augment_keyword.is_some()
            || class.extends_clause.is_some()
            || class.with_clause.is_some()
            || class.implements_clause.is_some()
        {
            return;
        }
        let has_fields = self
            .formal_parameters(self.primary_parameters(node))
            .iter()
            .any(|&parameter| self.is_declaring(parameter));
        let mut methods = 0;
        let mut is_abstract = false;
        for &member in ast.list(self.members_of(node)) {
            match ast.node(member) {
                Node::FieldDeclaration(_) => return,
                Node::MethodDeclaration(method) => {
                    if method.property_keyword.is_some() {
                        return;
                    }
                    methods += 1;
                    is_abstract = method.external_keyword.is_none()
                        && matches!(ast.node(method.body), Node::EmptyFunctionBody(_));
                }
                _ => {}
            }
        }
        if methods == 1
            && is_abstract
            && !has_fields
            && let Some(name) = scope::name_of(ast, class.name_part)
        {
            self.report_token(ONE_MEMBER, name, "Unnecessary use of an abstract class.");
        }
    }

    fn setters(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        let members = self.members_of(node);
        for &member in ast.list(members) {
            let Node::MethodDeclaration(method) = ast.node(member) else {
                continue;
            };
            if !self.is_setter(method.property_keyword) {
                continue;
            }
            let name = ast.lexeme(method.name);
            if self.has_getter(node, name) {
                continue;
            }
            let is_extension_type = matches!(ast.node(node), Node::ExtensionTypeDeclaration(_));
            let answer = if is_extension_type || method.modifier_keyword.is_some() {
                Some(false)
            } else {
                let setter = self.overridden(node, name, Kind::Write)?;
                let getter = self.overridden(node, name, Kind::Read)?;
                match (setter.is_there, getter.of_super) {
                    (Answer::Yes, _) | (_, Inherited::From(_)) => Some(true),
                    (Answer::No, Inherited::No) => Some(false),
                    _ => None,
                }
            };
            match answer {
                Some(true) => {}
                Some(false) => {
                    self.report_token(SETTERS, method.name, "Setter has no corresponding getter.");
                }
                None => self.mark_uncertain_token(SETTERS, method.name),
            }
        }
        Ok(())
    }

    fn has_getter(&self, declaration: NodeId, name: &str) -> bool {
        let ast = self.ast;
        let is_member =
            self.members_named(declaration, name)
                .iter()
                .any(|&member| match ast.node(member) {
                    Node::MethodDeclaration(method) => method
                        .property_keyword
                        .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwGet),
                    Node::FieldDeclaration(_) => true,
                    _ => false,
                });
        is_member
            || self
                .primary_of(declaration)
                .is_some_and(|primary| self.declaring_parameter(primary, name).is_some())
    }
}
