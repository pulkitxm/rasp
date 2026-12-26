use std::collections::HashMap;

use super::index::Index;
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

pub(super) type Names<'a> = HashMap<&'a str, Declaration>;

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
    skips_open_cases: bool,
    index: &'a Index<'a>,
}

impl Search<'_> {
    fn matches(&self, token: TokenId) -> bool {
        self.ast.lexeme(token) == self.name
    }

    fn token(&self, token: Option<TokenId>) -> Option<TokenId> {
        token.filter(|&token| self.matches(token))
    }

    fn variable(&self, list: NodeId) -> Option<TokenId> {
        if let Some(names) = self.index.large_declarations.get(&list) {
            return names.get(self.name).copied();
        }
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
        if let Some(names) = self.index.large_declarations.get(&pattern) {
            return names.get(self.name).copied();
        }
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

    fn among(&self, declarations: NodeList) -> Option<Declaration> {
        let mut found = None;
        for &declaration in self.ast.list(declarations) {
            each_name(self.ast, declaration, &mut |name, declared| {
                if found.is_none() && self.matches(name) {
                    found = Some(declared);
                }
            });
            if found.is_some() {
                break;
            }
        }
        found
    }

    fn parameters(&self, list: Option<NodeId>, with_fields: bool) -> Option<Declaration> {
        let parameter = self.index.parameter(self.ast, list?, self.name)?;
        let is_shown =
            with_fields || matches!(self.ast.node(parameter), Node::RegularFormalParameter(_));
        parameter_name(self.ast, parameter)
            .filter(|_| is_shown)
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

    fn loop_variable(&self, parts: NodeId, from: NodeId) -> Option<Declaration> {
        let is_outside = parts == from && self.is_loop_over_values(parts);
        (!is_outside).then(|| self.loop_parts(parts)).flatten()
    }

    fn is_loop_over_values(&self, parts: NodeId) -> bool {
        matches!(
            self.ast.node(parts),
            Node::ForEachPartsWithDeclaration(_) | Node::ForEachPartsWithPattern(_)
        )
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

    fn above(&self, node: NodeId) -> Option<Declaration> {
        let mut is_closed = !self.skips_open_cases;
        let mut from = node;
        let mut next = self.ast.parent(node);
        while let Some(scope) = next {
            let next_scope = self.ast.parent(scope);
            let is_open_case = !is_closed
                && match self.ast.node(scope) {
                    Node::IfStatement(statement) => statement.then_statement == from,
                    Node::IfElement(element) => element.then_element == from,
                    _ => false,
                };
            let found = if is_open_case {
                None
            } else if !is_closed {
                self.whole_scope(scope, from)
            } else {
                self.scope(scope, from)
            };
            if let Some(found) = found
                && !(self.skips_locals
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
            is_closed |= matches!(
                self.ast.node(scope),
                Node::Block(_)
                    | Node::CatchClause(_)
                    | Node::ForElement(_)
                    | Node::ForStatement(_)
                    | Node::FunctionExpression(_)
                    | Node::GuardedPattern(_)
                    | Node::SwitchCase(_)
                    | Node::SwitchDefault(_)
                    | Node::SwitchExpressionCase(_)
                    | Node::SwitchPatternCase(_)
            ) && !next_scope.is_some_and(|above| self.is_guard(above, scope));
            from = scope;
            next = next_scope;
        }
        None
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
        let node = self.index.parameter(self.ast, list, self.name)?;
        let Node::RegularFormalParameter(parameter) = self.ast.node(node) else {
            return None;
        };
        let is_field = all || parameter.const_final_or_var_keyword.is_some();
        parameter
            .name
            .filter(|_| is_field)
            .map(|name| Declaration::Member(node, name))
    }

    fn primary_parameters(&self, member: NodeId, with_fields: bool) -> Option<Declaration> {
        let list = primary_constructor(self.ast, member)?;
        let found = self.parameters(Some(list), with_fields)?;
        let is_field = self.declaring(list, false).is_some();
        (with_fields || !is_field).then_some(found)
    }

    fn is_guard(&self, scope: NodeId, from: NodeId) -> bool {
        matches!(self.ast.node(scope), Node::SwitchPatternCase(member)
            if member.guarded_pattern == from)
    }

    fn scope(&self, scope: NodeId, from: NodeId) -> Option<Declaration> {
        if self.is_guard(scope, from) {
            return self.case(Some(from));
        }
        self.whole_scope(scope, from)
    }

    fn whole_scope(&self, scope: NodeId, from: NodeId) -> Option<Declaration> {
        if let Some(names) = self.index.large_scopes.get(&scope) {
            return names.get(self.name).copied();
        }
        match self.ast.node(scope) {
            Node::Block(block) => self.among(block.statements),
            Node::SwitchCase(member) => self.among(member.statements),
            Node::SwitchDefault(member) => self.among(member.statements),
            Node::SwitchPatternCase(member) => self
                .among(member.statements)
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
            Node::ForStatement(node) => self.loop_variable(node.for_loop_parts, from),
            Node::ForElement(node) => self.loop_variable(node.for_loop_parts, from),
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
            Node::BlockClassBody(body) => self.among(body.members),
            Node::BlockEnumBody(body) => self
                .among(body.constants)
                .or_else(|| self.among(body.members)),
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
            _ => None,
        }
    }
}

pub(super) fn parameter_name(ast: &Ast, node: NodeId) -> Option<TokenId> {
    match ast.node(node) {
        Node::RegularFormalParameter(parameter) => parameter.name,
        Node::FieldFormalParameter(parameter) => Some(parameter.name),
        Node::SuperFormalParameter(parameter) => Some(parameter.name),
        _ => None,
    }
}

pub(super) fn name_of(ast: &Ast, part: NodeId) -> Option<TokenId> {
    match ast.node(part) {
        Node::NameWithTypeParameters(part) => Some(part.type_name),
        Node::PrimaryConstructorDeclaration(part) => Some(part.type_name),
        _ => None,
    }
}

pub(super) fn variables(ast: &Ast, list: NodeId) -> impl Iterator<Item = TokenId> + '_ {
    let variables = match ast.node(list) {
        Node::VariableDeclarationList(list) => ast.list(list.variables),
        _ => &[],
    };
    variables
        .iter()
        .filter_map(|&variable| match ast.node(variable) {
            Node::VariableDeclaration(variable) => Some(variable.name),
            _ => None,
        })
}

pub(super) fn most_names(ast: &Ast, declaration: NodeId) -> usize {
    match ast.node(declaration) {
        Node::VariableDeclarationStatement(statement) => {
            variables(ast, statement.variables).count()
        }
        Node::FieldDeclaration(field) => variables(ast, field.fields).count(),
        _ => 1,
    }
}

pub(super) fn declared_names<'a>(ast: &'a Ast, declaration: NodeId, names: &mut Names<'a>) {
    each_name(ast, declaration, &mut |name, declared| {
        _ = names.entry(ast.lexeme(name)).or_insert(declared);
    });
}

pub(super) fn each_name(
    ast: &Ast,
    declaration: NodeId,
    add: &mut impl FnMut(TokenId, Declaration),
) {
    let mut declaration = declaration;
    while let Node::LabeledStatement(labeled) = ast.node(declaration) {
        declaration = labeled.statement;
    }
    match ast.node(declaration) {
        Node::VariableDeclarationStatement(statement) => {
            variables(ast, statement.variables)
                .for_each(|name| add(name, Declaration::Local(name)));
        }
        Node::PatternVariableDeclarationStatement(statement) => {
            if let Node::PatternVariableDeclaration(pattern) = ast.node(statement.declaration) {
                walk(ast, pattern.pattern, &mut |node| {
                    if let Node::DeclaredVariablePattern(variable) = ast.node(node) {
                        add(variable.name, Declaration::Local(variable.name));
                    }
                });
            }
        }
        Node::FunctionDeclarationStatement(statement) => {
            if let Node::FunctionDeclaration(function) = ast.node(statement.function_declaration) {
                add(function.name, Declaration::Function(function.name));
            }
        }
        Node::FieldDeclaration(field) => {
            variables(ast, field.fields)
                .for_each(|name| add(name, Declaration::Member(declaration, name)));
        }
        Node::MethodDeclaration(method) if method.operator_keyword.is_none() => {
            add(method.name, Declaration::Member(declaration, method.name));
        }
        Node::EnumConstantDeclaration(constant) => {
            add(
                constant.name,
                Declaration::Member(declaration, constant.name),
            );
        }
        _ => {}
    }
}

pub(super) fn resolve<'a>(
    ast: &'a Ast,
    node: NodeId,
    name: &'a str,
    has_wildcards: bool,
    index: &'a Index<'a>,
) -> Option<Declaration> {
    let search = Search {
        ast,
        name,
        skips_locals: has_wildcards && name == "_",
        skips_open_cases: false,
        index,
    };
    search.above(node)
}

pub(super) fn resolve_this<'a>(
    ast: &'a Ast,
    this: NodeId,
    name: &'a str,
    skips_locals: bool,
    index: &'a Index<'a>,
) -> Option<Declaration> {
    let search = Search {
        ast,
        name,
        skips_locals,
        skips_open_cases: true,
        index,
    };
    search.above(this)
}

pub(super) fn is_in_values_of_own_loop<'a>(
    ast: &'a Ast,
    node: NodeId,
    name: &'a str,
    index: &'a Index<'a>,
) -> bool {
    let search = Search {
        ast,
        name,
        skips_locals: false,
        skips_open_cases: false,
        index,
    };
    let mut next = Some(node);
    while let Some(node) = next {
        if search.is_loop_over_values(node) && search.loop_parts(node).is_some() {
            return true;
        }
        next = ast.parent(node);
    }
    false
}

pub(super) fn shared_names(ast: &Ast) -> Names<'_> {
    let mut names = Names::new();
    let Node::CompilationUnit(unit) = ast.node(ast.root) else {
        return names;
    };
    for &node in ast.list(unit.declarations) {
        let name = match ast.node(node) {
            Node::TopLevelVariableDeclaration(variables) => {
                if let Node::VariableDeclarationList(list) = ast.node(variables.variables) {
                    for &variable in ast.list(list.variables) {
                        if let Node::VariableDeclaration(declaration) = ast.node(variable) {
                            let name = declaration.name;
                            let found = Declaration::TopLevel(variable, name);
                            _ = names.entry(ast.lexeme(name)).or_insert(found);
                        }
                    }
                }
                None
            }
            Node::FunctionDeclaration(node) => Some(node.name),
            Node::ClassDeclaration(node) => name_of(ast, node.name_part),
            Node::EnumDeclaration(node) => name_of(ast, node.name_part),
            Node::ExtensionTypeDeclaration(node) => name_of(ast, node.name_part),
            Node::ClassTypeAlias(node) => Some(node.name),
            Node::MixinDeclaration(node) => Some(node.name),
            Node::ExtensionDeclaration(node) => node.name,
            Node::FunctionTypeAlias(node) => Some(node.name),
            Node::GenericTypeAlias(node) => Some(node.name),
            _ => None,
        };
        if let Some(name) = name {
            let found = Declaration::TopLevel(node, name);
            _ = names.entry(ast.lexeme(name)).or_insert(found);
        }
    }
    for &directive in ast.list(unit.directives) {
        if let Node::ImportDirective(import) = ast.node(directive)
            && let Some(prefix) = import.prefix
        {
            let name = ast.text(prefix);
            _ = names.entry(name).or_insert(Declaration::Prefix);
        }
    }
    names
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
