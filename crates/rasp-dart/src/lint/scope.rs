use crate::ast::{Ast, Node, NodeId, NodeList};
use crate::token::TokenId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declaration {
    Local(TokenId),
    Function(TokenId),
    Parameter(TokenId),
    TypeParameter(TokenId),
    Member(NodeId, TokenId),
    TopLevel(NodeId, TokenId),
    Prefix,
}

pub(super) fn is_reference(ast: &Ast, identifier: NodeId) -> bool {
    let Some(parent) = ast.parent(identifier) else {
        return false;
    };
    match ast.node(parent) {
        Node::PropertyAccess(_)
        | Node::ConstructorName(_)
        | Node::ConstructorSelector(_)
        | Node::ShowCombinator(_)
        | Node::HideCombinator(_)
        | Node::ImportDirective(_)
        | Node::SuperConstructorInvocation(_)
        | Node::RedirectingConstructorInvocation(_)
        | Node::DotShorthandConstructorInvocation(_)
        | Node::DotShorthandInvocation(_)
        | Node::DotShorthandPropertyAccess(_) => match ast.node(parent) {
            Node::PropertyAccess(access) => access.target == Some(identifier),
            _ => false,
        },
        Node::PrefixedIdentifier(node) => node.prefix == identifier,
        Node::MethodInvocation(node) => {
            node.target == Some(identifier)
                || (node.target.is_none()
                    && node.operator.is_none()
                    && node.method_name == identifier)
        }
        Node::ConstructorFieldInitializer(node) => node.expression == identifier,
        Node::Annotation(node) => node.name == identifier,
        _ => true,
    }
}

pub(super) fn walk(ast: &Ast, root: NodeId, visit: &mut impl FnMut(NodeId)) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        visit(node);
        let start = stack.len();
        ast.for_each_child(node, &mut |child| stack.push(child));
        stack[start..].reverse();
    }
}

struct Search<'a> {
    ast: &'a Ast,
    name: &'a str,
    skips_locals: bool,
}

impl Search<'_> {
    fn matches(&self, token: TokenId) -> bool {
        self.ast.lexeme(token) == self.name
    }

    fn token(&self, token: Option<TokenId>) -> Option<TokenId> {
        token.filter(|&token| self.matches(token))
    }

    fn variable(&self, list: NodeId) -> Option<TokenId> {
        let Node::VariableDeclarationList(list) = self.ast.node(list) else {
            return None;
        };
        self.ast
            .list(list.variables)
            .iter()
            .find_map(|&variable| match self.ast.node(variable) {
                Node::VariableDeclaration(variable) => self.token(Some(variable.name)),
                _ => None,
            })
    }

    fn pattern(&self, pattern: NodeId) -> Option<TokenId> {
        let mut found = None;
        walk(self.ast, pattern, &mut |node| {
            if let Node::DeclaredVariablePattern(variable) = self.ast.node(node)
                && self.matches(variable.name)
                && found.is_none()
            {
                found = Some(variable.name);
            }
        });
        found
    }

    fn statements(&self, statements: NodeList) -> Option<Declaration> {
        self.ast.list(statements).iter().find_map(|&statement| {
            let mut statement = statement;
            while let Node::LabeledStatement(labeled) = self.ast.node(statement) {
                statement = labeled.statement;
            }
            match self.ast.node(statement) {
                Node::VariableDeclarationStatement(statement) => {
                    self.variable(statement.variables).map(Declaration::Local)
                }
                Node::PatternVariableDeclarationStatement(statement) => {
                    match self.ast.node(statement.declaration) {
                        Node::PatternVariableDeclaration(declaration) => {
                            self.pattern(declaration.pattern).map(Declaration::Local)
                        }
                        _ => None,
                    }
                }
                Node::FunctionDeclarationStatement(statement) => {
                    match self.ast.node(statement.function_declaration) {
                        Node::FunctionDeclaration(function) => {
                            self.token(Some(function.name)).map(Declaration::Function)
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        })
    }

    fn parameters(&self, list: Option<NodeId>, with_fields: bool) -> Option<Declaration> {
        let Node::FormalParameterList(list) = self.ast.node(list?) else {
            return None;
        };
        self.ast
            .list(list.parameters)
            .iter()
            .find_map(|&parameter| match self.ast.node(parameter) {
                Node::RegularFormalParameter(parameter) => self.token(parameter.name),
                Node::FieldFormalParameter(parameter) if with_fields => {
                    self.token(Some(parameter.name))
                }
                Node::SuperFormalParameter(parameter) if with_fields => {
                    self.token(Some(parameter.name))
                }
                _ => None,
            })
            .map(Declaration::Parameter)
    }

    fn type_parameter(&self, list: Option<NodeId>) -> Option<Declaration> {
        let Node::TypeParameterList(list) = self.ast.node(list?) else {
            return None;
        };
        self.ast
            .list(list.type_parameters)
            .iter()
            .find_map(|&parameter| match self.ast.node(parameter) {
                Node::TypeParameter(parameter) => self.token(Some(parameter.name)),
                _ => None,
            })
            .map(Declaration::TypeParameter)
    }

    fn loop_parts(&self, parts: NodeId) -> Option<Declaration> {
        match self.ast.node(parts) {
            Node::ForPartsWithDeclarations(parts) => self.variable(parts.variables),
            Node::ForPartsWithPattern(parts) => match self.ast.node(parts.variables) {
                Node::PatternVariableDeclaration(declaration) => self.pattern(declaration.pattern),
                _ => None,
            },
            Node::ForEachPartsWithDeclaration(parts) => match self.ast.node(parts.loop_variable) {
                Node::DeclaredIdentifier(variable) => self.token(Some(variable.name)),
                _ => None,
            },
            Node::ForEachPartsWithPattern(parts) => self.pattern(parts.pattern),
            _ => None,
        }
        .map(Declaration::Local)
    }

    fn case(&self, clause: Option<NodeId>) -> Option<Declaration> {
        let mut node = clause?;
        if let Node::CaseClause(clause) = self.ast.node(node) {
            node = clause.guarded_pattern;
        }
        let Node::GuardedPattern(guarded) = self.ast.node(node) else {
            return None;
        };
        self.pattern(guarded.pattern).map(Declaration::Local)
    }

    fn members(&self, members: NodeList) -> Option<Declaration> {
        self.ast
            .list(members)
            .iter()
            .find_map(|&member| match self.ast.node(member) {
                Node::FieldDeclaration(field) => self
                    .variable(field.fields)
                    .map(|name| Declaration::Member(member, name)),
                Node::MethodDeclaration(method) if method.operator_keyword.is_none() => self
                    .token(Some(method.name))
                    .map(|name| Declaration::Member(member, name)),
                Node::EnumConstantDeclaration(constant) => self
                    .token(Some(constant.name))
                    .map(|name| Declaration::Member(member, name)),
                _ => None,
            })
    }

    fn name_part(&self, part: NodeId, from: NodeId) -> Option<Declaration> {
        match self.ast.node(part) {
            Node::NameWithTypeParameters(part) => self.type_parameter(part.type_parameters),
            Node::PrimaryConstructorDeclaration(primary) => {
                let is_extension_type = self.ast.parent(part).is_some_and(|parent| {
                    matches!(self.ast.node(parent), Node::ExtensionTypeDeclaration(_))
                });
                let field = if from != part {
                    self.declaring(primary.formal_parameters, is_extension_type)
                } else {
                    None
                };
                field.or_else(|| self.type_parameter(primary.type_parameters))
            }
            _ => None,
        }
    }

    fn declaring(&self, list: NodeId, all: bool) -> Option<Declaration> {
        let Node::FormalParameterList(list) = self.ast.node(list) else {
            return None;
        };
        self.ast.list(list.parameters).iter().find_map(|&node| {
            let Node::RegularFormalParameter(parameter) = self.ast.node(node) else {
                return None;
            };
            let is_field = all || parameter.const_final_or_var_keyword.is_some();
            self.token(parameter.name.filter(|_| is_field))
                .map(|name| Declaration::Member(node, name))
        })
    }

    fn top_level(&self, declarations: NodeList) -> Option<Declaration> {
        self.ast.list(declarations).iter().find_map(|&node| {
            let name = match self.ast.node(node) {
                Node::TopLevelVariableDeclaration(node) => {
                    return self.variable(node.variables).map(|name| {
                        Declaration::TopLevel(node_of(self.ast, name, node.variables), name)
                    });
                }
                Node::FunctionDeclaration(node) => Some(node.name),
                Node::ClassDeclaration(node) => name_of(self.ast, node.name_part),
                Node::EnumDeclaration(node) => name_of(self.ast, node.name_part),
                Node::ExtensionTypeDeclaration(node) => name_of(self.ast, node.name_part),
                Node::ClassTypeAlias(node) => Some(node.name),
                Node::MixinDeclaration(node) => Some(node.name),
                Node::ExtensionDeclaration(node) => node.name,
                Node::FunctionTypeAlias(node) => Some(node.name),
                Node::GenericTypeAlias(node) => Some(node.name),
                _ => None,
            };
            self.token(name)
                .map(|name| Declaration::TopLevel(node, name))
        })
    }

    fn prefix(&self, directives: NodeList) -> Option<Declaration> {
        self.ast
            .list(directives)
            .iter()
            .any(|&directive| {
                matches!(self.ast.node(directive), Node::ImportDirective(import)
                    if import.prefix.is_some_and(|prefix| self.ast.text(prefix) == self.name))
            })
            .then_some(Declaration::Prefix)
    }

    fn primary_parameters(&self, member: NodeId, with_fields: bool) -> Option<Declaration> {
        let list = primary_constructor(self.ast, member)?;
        let found = self.parameters(Some(list), with_fields)?;
        let is_field = self.declaring(list, false).is_some();
        (with_fields || !is_field).then_some(found)
    }

    fn scope(&self, scope: NodeId, from: NodeId) -> Option<Declaration> {
        match self.ast.node(scope) {
            Node::Block(block) => self.statements(block.statements),
            Node::SwitchCase(member) => self.statements(member.statements),
            Node::SwitchDefault(member) => self.statements(member.statements),
            Node::SwitchPatternCase(member) => self
                .statements(member.statements)
                .or_else(|| self.case(Some(member.guarded_pattern))),
            Node::SwitchExpressionCase(member) => self.case(Some(member.guarded_pattern)),
            Node::IfStatement(node)
                if from != node.expression && node.else_statement != Some(from) =>
            {
                self.case(node.case_clause)
            }
            Node::IfElement(node) if from != node.expression && node.else_element != Some(from) => {
                self.case(node.case_clause)
            }
            Node::ForStatement(node) => self.loop_parts(node.for_loop_parts),
            Node::ForElement(node) => self.loop_parts(node.for_loop_parts),
            Node::CatchClause(clause) if clause.body == from => {
                [clause.exception_parameter, clause.stack_trace_parameter]
                    .into_iter()
                    .flatten()
                    .find_map(|parameter| match self.ast.node(parameter) {
                        Node::CatchClauseParameter(parameter) => self.token(Some(parameter.name)),
                        _ => None,
                    })
                    .map(Declaration::Local)
            }
            Node::FunctionExpression(function) => self
                .parameters(function.parameters.filter(|&list| list != from), true)
                .or_else(|| self.type_parameter(function.type_parameters)),
            Node::MethodDeclaration(method) => self
                .parameters(method.parameters.filter(|&list| list != from), true)
                .or_else(|| self.type_parameter(method.type_parameters)),
            Node::ConstructorDeclaration(constructor) if constructor.parameters != from => {
                self.parameters(Some(constructor.parameters), constructor.body != from)
            }
            Node::BlockClassBody(body) => self.members(body.members),
            Node::BlockEnumBody(body) => self
                .members(body.constants)
                .or_else(|| self.members(body.members)),
            Node::ClassDeclaration(class) => self.name_part(class.name_part, from),
            Node::EnumDeclaration(node) => self.name_part(node.name_part, from),
            Node::ExtensionTypeDeclaration(node) => self.name_part(node.name_part, from),
            Node::MixinDeclaration(node) => self.type_parameter(node.type_parameters),
            Node::ClassTypeAlias(node) => self.type_parameter(node.type_parameters),
            Node::GenericTypeAlias(node) => self.type_parameter(node.type_parameters),
            Node::FunctionTypeAlias(node) => self.type_parameter(node.type_parameters),
            Node::GenericFunctionType(node) => self.type_parameter(node.type_parameters),
            Node::ExtensionDeclaration(node) => self.type_parameter(node.type_parameters),
            Node::FieldDeclaration(field) if field.static_keyword.is_none() => {
                let is_late = matches!(self.ast.node(field.fields),
                    Node::VariableDeclarationList(list) if list.late_keyword.is_some());
                self.primary_parameters(scope, true).filter(|_| !is_late)
            }
            Node::PrimaryConstructorBody(primary) => {
                self.primary_parameters(scope, primary.body != from)
            }
            Node::CompilationUnit(unit) => self
                .top_level(unit.declarations)
                .or_else(|| self.prefix(unit.directives)),
            _ => None,
        }
    }
}

fn node_of(ast: &Ast, name: TokenId, list: NodeId) -> NodeId {
    let Node::VariableDeclarationList(variables) = ast.node(list) else {
        return list;
    };
    ast.list(variables.variables)
        .iter()
        .copied()
        .find(|&variable| ast.begin(variable) == name)
        .unwrap_or(list)
}

pub(super) fn name_of(ast: &Ast, part: NodeId) -> Option<TokenId> {
    match ast.node(part) {
        Node::NameWithTypeParameters(part) => Some(part.type_name),
        Node::PrimaryConstructorDeclaration(part) => Some(part.type_name),
        _ => None,
    }
}

pub(super) fn resolve(
    ast: &Ast,
    node: NodeId,
    name: &str,
    has_wildcards: bool,
) -> Option<Declaration> {
    let search = Search {
        ast,
        name,
        skips_locals: has_wildcards && name == "_",
    };
    let mut from = node;
    let mut next = ast.parent(node);
    while let Some(scope) = next {
        if let Some(found) = search.scope(scope, from)
            && !(search.skips_locals
                && matches!(
                    found,
                    Declaration::Local(_)
                        | Declaration::Function(_)
                        | Declaration::Parameter(_)
                        | Declaration::TypeParameter(_)
                ))
        {
            return Some(found);
        }
        from = scope;
        next = ast.parent(scope);
    }
    None
}

pub(super) fn top_level(ast: &Ast, name: &str) -> Option<NodeId> {
    let Node::CompilationUnit(unit) = ast.node(ast.root) else {
        return None;
    };
    let search = Search {
        ast,
        name,
        skips_locals: false,
    };
    match search.top_level(unit.declarations)? {
        Declaration::TopLevel(node, _) => Some(node),
        _ => None,
    }
}

pub(super) fn primary_constructor(ast: &Ast, member: NodeId) -> Option<NodeId> {
    let name_part = match ast.node(ast.parent(ast.parent(member)?)?) {
        Node::ClassDeclaration(class) => class.name_part,
        Node::EnumDeclaration(declaration) => declaration.name_part,
        _ => return None,
    };
    match ast.node(name_part) {
        Node::PrimaryConstructorDeclaration(primary) => Some(primary.formal_parameters),
        _ => None,
    }
}

pub(super) fn is_primary_field(ast: &Ast, name_part: NodeId, name: &str) -> bool {
    let search = Search {
        ast,
        name,
        skips_locals: false,
    };
    matches!(ast.node(name_part), Node::PrimaryConstructorDeclaration(primary)
        if search.declaring(primary.formal_parameters, false).is_some())
}

pub(super) fn member(ast: &Ast, members: NodeList, name: &str) -> Option<NodeId> {
    let search = Search {
        ast,
        name,
        skips_locals: false,
    };
    match search.members(members)? {
        Declaration::Member(node, _) => Some(node),
        _ => None,
    }
}
