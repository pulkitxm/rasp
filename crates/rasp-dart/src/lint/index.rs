use std::collections::HashMap;

use super::Linter;
use super::declarations::{Field, is_named};
use super::scope::{self, Names};
use crate::ast::{Ast, Node, NodeId, NodeList};
use crate::token::TokenId;

const FEW: usize = 16;

#[derive(Debug, Default)]
pub(super) struct Index<'a> {
    members: HashMap<NodeId, HashMap<&'a str, Vec<NodeId>>>,
    owners: HashMap<&'a str, Vec<NodeId>>,
    pub(super) large_scopes: HashMap<NodeId, Names<'a>>,
    large_lists: HashMap<NodeId, Parameters<'a>>,
    pub(super) large_declarations: HashMap<NodeId, HashMap<&'a str, TokenId>>,
}

#[derive(Debug, Default)]
struct Parameters<'a> {
    names: HashMap<&'a str, NodeId>,
    positional: Vec<NodeId>,
    of_super: HashMap<NodeId, usize>,
}

impl<'a> Parameters<'a> {
    fn new(ast: &'a Ast, parameters: &[NodeId]) -> Self {
        let mut found = Self::default();
        for &parameter in parameters {
            if let Some(name) = scope::parameter_name(ast, parameter) {
                _ = found.names.entry(ast.lexeme(name)).or_insert(parameter);
            }
            if is_named(ast, parameter) {
                continue;
            }
            found.positional.push(parameter);
            if matches!(ast.node(parameter), Node::SuperFormalParameter(_)) {
                let place = found.of_super.len();
                _ = found.of_super.insert(parameter, place);
            }
        }
        found
    }
}

impl<'a> Index<'a> {
    fn new(ast: &'a Ast) -> Self {
        let mut index = Self::default();
        scope::walk(ast, ast.root, &mut |node| match ast.node(node) {
            Node::BlockClassBody(body) => {
                index.add_members(ast, node, body.members);
                index.add_scope(ast, node, &[body.members]);
            }
            Node::BlockEnumBody(body) => {
                index.add_members(ast, node, body.members);
                index.add_scope(ast, node, &[body.constants, body.members]);
            }
            Node::Block(block) => index.add_scope(ast, node, &[block.statements]),
            Node::VariableDeclarationList(_) => {
                index.add_declaration(ast, node, scope::variables(ast, node).collect());
            }
            Node::ForEachPartsWithPattern(parts) => index.add_pattern(ast, parts.pattern),
            Node::PatternVariableDeclaration(parts) => index.add_pattern(ast, parts.pattern),
            Node::GuardedPattern(guarded) => index.add_pattern(ast, guarded.pattern),
            Node::FormalParameterList(list) => index.add_parameters(ast, node, list.parameters),
            Node::PrimaryConstructorDeclaration(primary) => {
                if let (Some(owner), Node::FormalParameterList(list)) =
                    (ast.parent(node), ast.node(primary.formal_parameters))
                {
                    for &parameter in ast.list(list.parameters) {
                        if let Some(name) = scope::parameter_name(ast, parameter) {
                            index.add_owner(ast.lexeme(name), owner);
                        }
                    }
                }
            }
            _ => {}
        });
        index
    }

    fn add_pattern(&mut self, ast: &'a Ast, pattern: NodeId) {
        let mut names = Vec::new();
        scope::walk(ast, pattern, &mut |node| {
            if let Node::DeclaredVariablePattern(variable) = ast.node(node) {
                names.push(variable.name);
            }
        });
        self.add_declaration(ast, pattern, names);
    }

    fn add_declaration(&mut self, ast: &'a Ast, node: NodeId, names: Vec<TokenId>) {
        if names.len() <= FEW {
            return;
        }
        let mut found = HashMap::new();
        for name in names {
            _ = found.entry(ast.lexeme(name)).or_insert(name);
        }
        _ = self.large_declarations.insert(node, found);
    }

    fn add_owner(&mut self, name: &'a str, owner: NodeId) {
        let known = self.owners.entry(name).or_default();
        if known.last() != Some(&owner) {
            known.push(owner);
        }
    }

    pub(super) fn is_only_in(&self, name: &str, owner: NodeId) -> bool {
        self.classes_with(name).iter().all(|&found| found == owner)
    }

    pub(super) fn classes_with(&self, name: &str) -> &[NodeId] {
        self.owners.get(name).map_or(&[], Vec::as_slice)
    }

    fn add_members(&mut self, ast: &'a Ast, body: NodeId, members: NodeList) {
        let Some(owner) = ast.parent(body) else {
            return;
        };
        let named = self.members.entry(owner).or_default();
        let mut names = Vec::new();
        let mut add = |name: &'a str, member| {
            named.entry(name).or_default().push(member);
            names.push(name);
        };
        for &member in ast.list(members) {
            match ast.node(member) {
                Node::FieldDeclaration(field) => {
                    for name in scope::variables(ast, field.fields) {
                        add(ast.lexeme(name), member);
                    }
                }
                Node::MethodDeclaration(method) => add(ast.lexeme(method.name), member),
                Node::ConstructorDeclaration(constructor) => {
                    let name = constructor.name.map_or("new", |name| ast.lexeme(name));
                    add(name, member);
                }
                _ => {}
            }
        }
        for name in names {
            self.add_owner(name, owner);
        }
    }

    fn add_parameters(&mut self, ast: &'a Ast, node: NodeId, parameters: NodeList) {
        let parameters = ast.list(parameters);
        if parameters.len() > FEW {
            _ = self
                .large_lists
                .insert(node, Parameters::new(ast, parameters));
        }
    }

    fn in_parameters<T>(
        &self,
        ast: &Ast,
        list: NodeId,
        find: impl Fn(&Parameters<'_>) -> Option<T>,
    ) -> Option<T> {
        if let Some(parameters) = self.large_lists.get(&list) {
            return find(parameters);
        }
        match ast.node(list) {
            Node::FormalParameterList(list) => {
                find(&Parameters::new(ast, ast.list(list.parameters)))
            }
            _ => None,
        }
    }

    pub(super) fn parameter(&self, ast: &Ast, list: NodeId, name: &str) -> Option<NodeId> {
        if let Some(parameters) = self.large_lists.get(&list) {
            return parameters.names.get(name).copied();
        }
        let Node::FormalParameterList(list) = ast.node(list) else {
            return None;
        };
        ast.list(list.parameters).iter().copied().find(|&node| {
            scope::parameter_name(ast, node).is_some_and(|found| ast.lexeme(found) == name)
        })
    }

    fn add_scope(&mut self, ast: &'a Ast, node: NodeId, lists: &[NodeList]) {
        let declarations = lists.iter().flat_map(|&list| ast.list(list));
        let count: usize = declarations
            .map(|&declaration| scope::most_names(ast, declaration))
            .sum();
        if count <= FEW {
            return;
        }
        let mut names = Names::new();
        for &list in lists {
            for &declaration in ast.list(list) {
                scope::declared_names(ast, declaration, &mut names);
            }
        }
        _ = self.large_scopes.insert(node, names);
    }
}

impl<'a> Linter<'a> {
    pub(super) fn index(&self) -> &Index<'a> {
        self.index.get_or_init(|| Index::new(self.ast))
    }

    pub(super) fn members_named(&self, owner: NodeId, name: &str) -> &[NodeId] {
        self.index()
            .members
            .get(&owner)
            .and_then(|named| named.get(name))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn parameter_named(&self, list: NodeId, name: &str) -> Option<NodeId> {
        self.index().parameter(self.ast, list, name)
    }

    pub(super) fn parameter_of_super(
        &self,
        list: NodeId,
        node: NodeId,
        superclass: NodeId,
    ) -> Option<NodeId> {
        let index = self.index();
        let place = index.in_parameters(self.ast, list, |parameters| {
            parameters.of_super.get(&node).copied()
        })?;
        index.in_parameters(self.ast, superclass, |parameters| {
            parameters.positional.get(place).copied()
        })
    }

    pub(super) fn declaring_parameter(&self, name_part: NodeId, name: &str) -> Option<NodeId> {
        let Node::PrimaryConstructorDeclaration(primary) = self.ast.node(name_part) else {
            return None;
        };
        self.parameter_named(primary.formal_parameters, name)
            .filter(|&parameter| self.is_declaring(parameter))
    }

    pub(super) fn field_named(&self, owner: NodeId, name: &str) -> Option<Field> {
        let ast = self.ast;
        self.members_named(owner, name)
            .iter()
            .find_map(|&member| match ast.node(member) {
                Node::FieldDeclaration(field) => self
                    .fields_of(field)
                    .into_iter()
                    .find(|field| ast.lexeme(field.name) == name),
                _ => None,
            })
    }

    pub(super) fn member_named(&self, owner: NodeId, name: &str) -> Option<NodeId> {
        self.members_named(owner, name)
            .iter()
            .copied()
            .find(|&member| !matches!(self.ast.node(member), Node::ConstructorDeclaration(_)))
    }
}
