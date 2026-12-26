use super::Linter;
use super::scope;
use crate::ast::{Ast, FieldDeclaration, Node, NodeId, NodeList};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, Debug)]
pub(super) enum Only {
    Arrow(NodeId),
    Returned(NodeId, TokenId),
    Run(NodeId),
}

impl Only {
    pub(super) const fn value(self) -> NodeId {
        match self {
            Self::Arrow(value) | Self::Returned(value, _) | Self::Run(value) => value,
        }
    }
}

pub(super) struct Field {
    pub(super) name: TokenId,
    pub(super) list: NodeId,
    pub(super) initializer: Option<NodeId>,
    pub(super) is_static: bool,
}

pub(super) struct Parameter {
    pub(super) name: TokenId,
    pub(super) ty: Option<NodeId>,
    pub(super) is_function: bool,
    pub(super) is_generic: bool,
    pub(super) is_named: bool,
}

pub(super) fn is_named(ast: &Ast, parameter: NodeId) -> bool {
    match ast.node(parameter) {
        Node::RegularFormalParameter(parameter) => parameter.kind.is_named(),
        Node::FieldFormalParameter(parameter) => parameter.kind.is_named(),
        Node::SuperFormalParameter(parameter) => parameter.kind.is_named(),
        _ => false,
    }
}

impl<'a> Linter<'a> {
    pub(super) fn owner(&self, member: NodeId) -> Option<NodeId> {
        self.ast.parent(self.ast.parent(member)?)
    }

    pub(super) fn members_of(&self, declaration: NodeId) -> NodeList {
        let ast = self.ast;
        let body = match ast.node(declaration) {
            Node::ClassDeclaration(class) => class.body,
            Node::EnumDeclaration(declaration) => declaration.body,
            Node::MixinDeclaration(mixin) => mixin.body,
            Node::ExtensionDeclaration(extension) => extension.body,
            Node::ExtensionTypeDeclaration(declaration) => declaration.body,
            _ => return NodeList::default(),
        };
        match ast.node(body) {
            Node::BlockClassBody(body) => body.members,
            Node::BlockEnumBody(body) => body.members,
            _ => NodeList::default(),
        }
    }

    pub(super) fn type_name_of(&self, declaration: NodeId) -> Option<TokenId> {
        let ast = self.ast;
        match ast.node(declaration) {
            Node::MixinDeclaration(mixin) => Some(mixin.name),
            _ => scope::name_of(ast, self.name_part_of(declaration)?),
        }
    }

    pub(super) fn name_part_of(&self, declaration: NodeId) -> Option<NodeId> {
        match self.ast.node(declaration) {
            Node::ClassDeclaration(class) => Some(class.name_part),
            Node::EnumDeclaration(declaration) => Some(declaration.name_part),
            Node::ExtensionTypeDeclaration(declaration) => Some(declaration.name_part),
            _ => None,
        }
    }

    pub(super) fn primary_of(&self, declaration: NodeId) -> Option<NodeId> {
        self.name_part_of(declaration)
            .filter(|&part| matches!(self.ast.node(part), Node::PrimaryConstructorDeclaration(_)))
    }

    pub(super) fn primary_parameters(&self, declaration: NodeId) -> Option<NodeId> {
        match self.ast.node(self.name_part_of(declaration)?) {
            Node::PrimaryConstructorDeclaration(primary) => Some(primary.formal_parameters),
            _ => None,
        }
    }

    pub(super) fn formal_parameters(&self, list: Option<NodeId>) -> &'a [NodeId] {
        let ast = self.ast;
        match list.map(|list| ast.node(list)) {
            Some(Node::FormalParameterList(list)) => ast.list(list.parameters),
            _ => &[],
        }
    }

    pub(super) fn is_setter(&self, keyword: Option<TokenId>) -> bool {
        keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwSet)
    }

    pub(super) fn is_abstract_api(&self, class: NodeId) -> bool {
        matches!(self.ast.node(class), Node::ClassDeclaration(class)
            if class.sealed_keyword.is_some()
                || class.abstract_keyword.is_some()
                    && (class.final_keyword.is_some() || class.interface_keyword.is_some()))
    }

    pub(super) fn is_getter(&self, keyword: Option<TokenId>) -> bool {
        keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwGet)
    }

    pub(super) fn primary_body(&self, primary: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        ast.list(self.members_of(ast.parent(primary)?))
            .iter()
            .copied()
            .find(|&member| matches!(ast.node(member), Node::PrimaryConstructorBody(_)))
    }

    pub(super) fn is_named_parameter(&self, node: NodeId) -> bool {
        is_named(self.ast, node)
    }

    pub(super) fn parameter_name(&self, node: NodeId) -> Option<TokenId> {
        scope::parameter_name(self.ast, node)
    }

    pub(super) fn fields_of(&self, declaration: &FieldDeclaration) -> Vec<Field> {
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(declaration.fields) else {
            return Vec::new();
        };
        ast.list(list.variables)
            .iter()
            .filter_map(|&variable| match ast.node(variable) {
                Node::VariableDeclaration(variable) => Some(Field {
                    name: variable.name,
                    list: declaration.fields,
                    initializer: variable.initializer,
                    is_static: declaration.static_keyword.is_some(),
                }),
                _ => None,
            })
            .collect()
    }

    pub(super) fn fields(&self, members: NodeList) -> Vec<Field> {
        let ast = self.ast;
        ast.list(members)
            .iter()
            .filter_map(|&member| match ast.node(member) {
                Node::FieldDeclaration(declaration) => Some(self.fields_of(declaration)),
                _ => None,
            })
            .flatten()
            .collect()
    }

    pub(super) fn parameters(&self, list: Option<NodeId>) -> Vec<Parameter> {
        let ast = self.ast;
        self.formal_parameters(list)
            .iter()
            .filter_map(|&parameter| match ast.node(parameter) {
                Node::RegularFormalParameter(parameter) => Some(Parameter {
                    name: parameter.name?,
                    ty: parameter.ty,
                    is_function: parameter.function_typed_suffix.is_some(),
                    is_generic: parameter.function_typed_suffix.is_some_and(|suffix| {
                        matches!(ast.node(suffix), Node::FunctionTypedFormalParameterSuffix(suffix)
                            if suffix.type_parameters.is_some())
                    }),
                    is_named: parameter.kind.is_named(),
                }),
                _ => None,
            })
            .collect()
    }

    pub(super) fn class_name(&self, member: NodeId) -> Option<&str> {
        let ast = self.ast;
        let class = self.owner(member)?;
        let name = match ast.node(class) {
            Node::ExtensionDeclaration(extension) => extension.name?,
            _ => self.type_name_of(class)?,
        };
        Some(ast.lexeme(name))
    }

    pub(super) fn is_final(&self, keyword: Option<TokenId>) -> bool {
        keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwFinal)
    }

    pub(super) fn is_declaring(&self, parameter: NodeId) -> bool {
        let ast = self.ast;
        let Node::RegularFormalParameter(formal) = ast.node(parameter) else {
            return false;
        };
        let owner = ast
            .parent(parameter)
            .and_then(|list| ast.parent(list))
            .filter(|&owner| matches!(ast.node(owner), Node::PrimaryConstructorDeclaration(_)));
        owner.is_some_and(|primary| {
            formal.const_final_or_var_keyword.is_some()
                || ast.parent(primary).is_some_and(|declaration| {
                    matches!(ast.node(declaration), Node::ExtensionTypeDeclaration(_))
                })
        })
    }

    pub(super) fn with_ancestors(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::once(node).chain(self.ancestors(node))
    }

    pub(super) fn ancestors(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.ast.parent(node), |&node| self.ast.parent(node))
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

    pub(super) fn unparenthesized(&self, mut node: NodeId) -> NodeId {
        while let Node::ParenthesizedExpression(inner) = self.ast.node(node) {
            node = inner.expression;
        }
        node
    }

    pub(super) fn only_expression(&self, body: NodeId) -> Option<Only> {
        let ast = self.ast;
        match ast.node(body) {
            Node::ExpressionFunctionBody(body) => Some(Only::Arrow(body.expression)),
            Node::BlockFunctionBody(body) => {
                let Node::Block(block) = ast.node(body.block) else {
                    return None;
                };
                let &[only] = ast.list(block.statements) else {
                    return None;
                };
                match ast.node(only) {
                    Node::ReturnStatement(statement) => Some(Only::Returned(
                        statement.expression?,
                        statement.return_keyword,
                    )),
                    Node::ExpressionStatement(statement) => Some(Only::Run(statement.expression)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
