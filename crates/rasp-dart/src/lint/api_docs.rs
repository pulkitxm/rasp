use std::collections::{HashMap, HashSet};

use super::inheritance::Kind;
use super::libraries::Answer;
use super::references::is_private;
use super::scope::name_of;
use super::{Linter, comments};
use crate::Result;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const RULE: &str = "public_member_api_docs";
const MESSAGE: &str = "Missing documentation for a public member.";

#[derive(Clone, Copy)]
struct Place {
    node: NodeId,
    name: TokenId,
    is_static: bool,
}

impl<'a> Linter<'a> {
    pub(super) fn public_api(&mut self) -> Result<()> {
        if !self.is_enabled(RULE) || !self.is_in_library_folder() {
            return Ok(());
        }
        let ast = self.ast;
        let Node::CompilationUnit(unit) = ast.node(ast.root) else {
            return Ok(());
        };
        let mut functions = Vec::new();
        for &node in ast.list(unit.declarations) {
            self.check_time()?;
            if self.is_internal(node)? {
                continue;
            }
            match ast.node(node) {
                Node::FunctionDeclaration(function)
                    if !matches!(ast.lexeme(function.name), "main") =>
                {
                    let keyword = function.property_keyword.map(|token| ast.kind(token));
                    functions.push((node, function.name, keyword));
                }
                Node::TopLevelVariableDeclaration(variables) => {
                    for name in self.variable_names(variables.variables) {
                        self.undocumented(node, name);
                    }
                }
                Node::ClassTypeAlias(alias) => self.undocumented(node, alias.name),
                Node::FunctionTypeAlias(alias) => self.undocumented(node, alias.name),
                Node::GenericTypeAlias(alias) => self.undocumented(node, alias.name),
                _ => self.public_type_declaration(node)?,
            }
        }
        let mut getters = HashMap::new();
        for &(node, name, keyword) in &functions {
            if keyword == Some(TokenKind::KwGet) {
                _ = getters.insert(ast.lexeme(name), node);
            }
        }
        for (node, name, keyword) in functions {
            let getter = getters.get(ast.lexeme(name)).copied();
            let is_checked = match keyword {
                Some(TokenKind::KwGet) => getter == Some(node),
                Some(TokenKind::KwSet) => {
                    getter.is_some_and(|getter| comments::of(ast, getter).is_none())
                }
                _ => true,
            };
            if is_checked {
                self.undocumented(node, name);
            }
        }
        Ok(())
    }

    fn undocumented(&mut self, node: NodeId, name: TokenId) {
        if !is_private(self.ast.lexeme(name)) && comments::of(self.ast, node).is_none() {
            self.report_token(RULE, name, MESSAGE);
        }
    }

    fn public_type_declaration(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        let (name, body) = match ast.node(node) {
            Node::ClassDeclaration(class) => (name_of(ast, class.name_part), class.body),
            Node::EnumDeclaration(class) => (name_of(ast, class.name_part), class.body),
            Node::ExtensionTypeDeclaration(class) => (name_of(ast, class.name_part), class.body),
            Node::MixinDeclaration(mixin) => (Some(mixin.name), mixin.body),
            Node::ExtensionDeclaration(extension) => (extension.name, extension.body),
            _ => return Ok(()),
        };
        let Some(name) = name.filter(|name| !is_private(ast.lexeme(*name))) else {
            return Ok(());
        };
        self.undocumented(node, name);
        self.methods(node)?;
        for &member in ast.list(self.members_of(node)) {
            match ast.node(member) {
                Node::FieldDeclaration(field) => {
                    let is_static = field.static_keyword.is_some();
                    if !is_static && matches!(ast.node(node), Node::ExtensionTypeDeclaration(_)) {
                        continue;
                    }
                    for name in self.variable_names(field.fields) {
                        let member = Place {
                            node: member,
                            name,
                            is_static,
                        };
                        _ = self.member(node, member, ast.lexeme(name), Kind::Read)?;
                    }
                }
                Node::ConstructorDeclaration(constructor)
                    if !matches!(ast.node(node), Node::EnumDeclaration(_))
                        && !self.is_abstract_api(node) =>
                {
                    let ty = constructor.type_name.map(|ty| ast.begin(ty));
                    let name = constructor.name.or(ty);
                    let keyword = constructor.new_keyword.or(constructor.factory_keyword);
                    let is_named_private = constructor
                        .name
                        .is_some_and(|name| is_private(ast.lexeme(name)));
                    if let Some(name) = name.or(keyword)
                        && !is_named_private
                    {
                        self.undocumented(member, name);
                    }
                }
                _ => {}
            }
        }
        match ast.node(node) {
            Node::EnumDeclaration(_) => {
                if let Node::BlockEnumBody(body) = ast.node(body) {
                    for &constant in ast.list(body.constants) {
                        if let Node::EnumConstantDeclaration(declaration) = ast.node(constant) {
                            self.undocumented(constant, declaration.name);
                        }
                    }
                }
            }
            Node::ClassDeclaration(class) => {
                self.primary(node, class.name_part)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn primary(&mut self, class: NodeId, name_part: NodeId) -> Result<()> {
        let ast = self.ast;
        let Node::PrimaryConstructorDeclaration(primary) = ast.node(name_part) else {
            return Ok(());
        };
        if let Node::FormalParameterList(list) = ast.node(primary.formal_parameters) {
            for &node in ast.list(list.parameters) {
                if let Node::RegularFormalParameter(parameter) = ast.node(node)
                    && parameter.const_final_or_var_keyword.is_some()
                    && let Some(name) = parameter.name
                {
                    let member = Place {
                        node,
                        name,
                        is_static: false,
                    };
                    _ = self.member(class, member, ast.lexeme(name), Kind::Read)?;
                }
            }
        }
        if self.is_abstract_api(class) {
            return Ok(());
        }
        if let Some(constructor) = self.primary_body(name_part) {
            if let Node::PrimaryConstructorBody(declaration) = ast.node(constructor) {
                self.undocumented(constructor, declaration.this_keyword);
            }
            return Ok(());
        }
        let name = match primary.constructor_name.map(|name| ast.node(name)) {
            Some(Node::PrimaryConstructorName(name)) => name.name,
            _ => primary.type_name,
        };
        if !is_private(ast.lexeme(name)) {
            self.report_token(RULE, name, MESSAGE);
        }
        Ok(())
    }

    fn methods(&mut self, class: NodeId) -> Result<()> {
        let ast = self.ast;
        let mut last = HashMap::new();
        for &node in ast.list(self.members_of(class)) {
            if let Node::MethodDeclaration(method) = ast.node(node)
                && method.property_keyword.map(|token| ast.kind(token)) == Some(TokenKind::KwGet)
            {
                _ = last.insert(ast.lexeme(method.name), node);
            }
        }
        let mut getters = HashSet::new();
        for is_getter_turn in [true, false] {
            for &node in ast.list(self.members_of(class)) {
                let Node::MethodDeclaration(method) = ast.node(node) else {
                    continue;
                };
                let name = ast.lexeme(method.name);
                let is_getter = self.is_getter(method.property_keyword);
                let is_setter = self.is_setter(method.property_keyword);
                let kind = if is_setter { Kind::Write } else { Kind::Read };
                if is_getter != is_getter_turn
                    || is_getter && last.get(name) != Some(&node)
                    || is_setter && !getters.contains(name)
                {
                    continue;
                }
                let member = Place {
                    node,
                    name: method.name,
                    is_static: method
                        .modifier_keyword
                        .is_some_and(|token| ast.kind(token) == TokenKind::KwStatic),
                };
                if self.member(class, member, self.key_of(method), kind)? && is_getter {
                    _ = getters.insert(name);
                }
            }
        }
        Ok(())
    }

    fn member(&mut self, class: NodeId, member: Place, name: &'a str, kind: Kind) -> Result<bool> {
        let ast = self.ast;
        if is_private(ast.lexeme(member.name)) || comments::of(ast, member.node).is_some() {
            return Ok(false);
        }
        let is_extension = matches!(ast.node(class), Node::ExtensionDeclaration(_));
        if !member.is_static && !is_extension {
            let overridden = self.overridden(class, name, kind)?;
            match overridden.is_there {
                Answer::Yes if overridden.has_conflict => {
                    self.mark_uncertain(RULE, member.node);
                    return Ok(false);
                }
                Answer::Yes => return Ok(false),
                Answer::No => {}
                Answer::Unknown => {
                    if !self.has_core_annotation(member.node, "override") {
                        self.mark_uncertain(RULE, member.node);
                    }
                    return Ok(false);
                }
            }
        }
        self.report_token(RULE, member.name, MESSAGE);
        Ok(true)
    }
}
