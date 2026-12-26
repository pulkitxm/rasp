use std::collections::{HashMap, HashSet};

use super::Linter;
use super::references::WILDCARDS;
use super::scope;
use crate::ast::{Ast, Node, NodeId, NodeList};
use crate::token::{TokenId, TokenKind};

#[derive(Debug, Default)]
pub(super) struct Bindings {
    targets: HashMap<NodeId, TokenId>,
    declarations: HashMap<TokenId, NodeId>,
    variables: HashMap<TokenId, NodeId>,
    uses: HashMap<TokenId, Vec<NodeId>>,
    patterns: HashMap<TokenId, Vec<NodeId>>,
    writes: HashSet<TokenId>,
    joined: HashSet<TokenId>,
}

impl Bindings {
    pub(super) fn target(&self, node: NodeId) -> Option<TokenId> {
        self.targets.get(&node).copied()
    }

    pub(super) fn declaration(&self, name: TokenId) -> Option<NodeId> {
        self.declarations.get(&name).copied()
    }

    pub(super) fn variable(&self, name: TokenId) -> Option<NodeId> {
        self.variables.get(&name).copied()
    }

    pub(super) fn uses(&self, declaration: TokenId) -> &[NodeId] {
        self.uses.get(&declaration).map_or(&[], Vec::as_slice)
    }

    pub(super) fn patterns(&self, declaration: TokenId) -> &[NodeId] {
        self.patterns.get(&declaration).map_or(&[], Vec::as_slice)
    }

    pub(super) fn is_changed(&self, declaration: TokenId) -> bool {
        self.writes.contains(&declaration)
    }

    pub(super) fn is_joined(&self, declaration: TokenId) -> bool {
        self.joined.contains(&declaration)
    }
}

enum Step {
    Visit(NodeId),
    Open(Vec<TokenId>),
    Close,
}

struct Binder<'a> {
    ast: &'a Ast,
    has_wildcards: bool,
    names: HashMap<&'a str, Vec<TokenId>>,
    scopes: Vec<Vec<TokenId>>,
    steps: Vec<Step>,
    bindings: Bindings,
}

pub(super) fn is_written(ast: &Ast, node: NodeId) -> bool {
    let changes = |operator| {
        matches!(
            ast.kind(operator),
            TokenKind::PlusPlus | TokenKind::MinusMinus
        )
    };
    match ast.parent(node).map(|parent| ast.node(parent)) {
        Some(Node::AssignmentExpression(assignment)) => assignment.left_hand_side == node,
        Some(Node::PostfixExpression(expression)) => changes(expression.operator),
        Some(Node::PrefixExpression(expression)) => changes(expression.operator),
        Some(Node::ForEachPartsWithIdentifier(parts)) => parts.identifier == node,
        _ => false,
    }
}

impl<'a> Binder<'a> {
    fn open(&mut self, names: Vec<TokenId>) {
        for &name in names.iter().rev() {
            self.names
                .entry(self.ast.lexeme(name))
                .or_default()
                .push(name);
        }
        self.scopes.push(names);
    }

    fn close(&mut self) {
        for name in self.scopes.pop().unwrap_or_default() {
            if let Some(known) = self.names.get_mut(self.ast.lexeme(name)) {
                _ = known.pop();
            }
        }
    }

    fn is_visible(&self, name: TokenId) -> bool {
        !(self.has_wildcards && self.ast.lexeme(name) == "_")
    }

    fn variables(&self, list: NodeId, names: &mut Vec<TokenId>) {
        if let Node::VariableDeclarationList(list) = self.ast.node(list) {
            for &variable in self.ast.list(list.variables) {
                if let Node::VariableDeclaration(variable) = self.ast.node(variable)
                    && self.is_visible(variable.name)
                {
                    names.push(variable.name);
                }
            }
        }
    }

    fn pattern(&mut self, pattern: NodeId, names: &mut Vec<TokenId>) {
        let ast = self.ast;
        let mut found = Vec::new();
        scope::walk(ast, pattern, &mut |node| {
            if let Node::DeclaredVariablePattern(variable) = ast.node(node) {
                found.push(variable.name);
            }
        });
        let mut known: HashSet<&str> = names.iter().map(|&name| ast.lexeme(name)).collect();
        for name in found {
            if !self.is_visible(name) {
                continue;
            }
            if known.insert(ast.lexeme(name)) {
                names.push(name);
            } else {
                _ = self.bindings.joined.insert(name);
            }
        }
    }

    fn statements(&self, statements: NodeList, names: &mut Vec<TokenId>) {
        for &statement in self.ast.list(statements) {
            scope::each_name(self.ast, statement, &mut |name, _| {
                if self.is_visible(name) {
                    names.push(name);
                }
            });
        }
    }

    fn type_parameters(&self, list: Option<NodeId>) -> Vec<TokenId> {
        let Some(Node::TypeParameterList(list)) = list.map(|list| self.ast.node(list)) else {
            return Vec::new();
        };
        let names = self.ast.list(list.type_parameters).iter();
        names
            .filter_map(|&parameter| match self.ast.node(parameter) {
                Node::TypeParameter(parameter) => Some(parameter.name),
                _ => None,
            })
            .filter(|&name| self.is_visible(name))
            .collect()
    }

    fn parameters(&self, list: Option<NodeId>, with_fields: bool) -> Vec<TokenId> {
        let Some(Node::FormalParameterList(list)) = list.map(|list| self.ast.node(list)) else {
            return Vec::new();
        };
        let names = self.ast.list(list.parameters).iter();
        names
            .filter_map(|&parameter| match self.ast.node(parameter) {
                Node::RegularFormalParameter(parameter) => parameter.name,
                Node::FieldFormalParameter(parameter) if with_fields => Some(parameter.name),
                Node::SuperFormalParameter(parameter) if with_fields => Some(parameter.name),
                _ => None,
            })
            .filter(|&name| self.is_visible(name))
            .collect()
    }

    fn primary_parameters(&self, member: NodeId, with_fields: bool) -> Vec<TokenId> {
        let ast = self.ast;
        let list = scope::primary_constructor(ast, member);
        let mut names = self.parameters(list, with_fields);
        if !with_fields
            && let Some(Node::FormalParameterList(list)) = list.map(|list| ast.node(list))
        {
            for &parameter in ast.list(list.parameters) {
                if let Node::RegularFormalParameter(parameter) = ast.node(parameter)
                    && parameter.const_final_or_var_keyword.is_some()
                {
                    names.retain(|&name| Some(name) != parameter.name);
                }
            }
        }
        names
    }

    fn class_members(&self, constants: &[NodeId], members: NodeList, steps: &mut Vec<Step>) {
        let ast = self.ast;
        steps.extend(constants.iter().copied().map(Step::Visit));
        let members = ast.list(members);
        let names = members
            .first()
            .map(|&member| self.primary_parameters(member, true))
            .unwrap_or_default();
        if names.is_empty() {
            steps.extend(members.iter().copied().map(Step::Visit));
            return;
        }
        let (fields, others): (Vec<NodeId>, Vec<NodeId>) =
            members.iter().partition(|&&member| match ast.node(member) {
                Node::FieldDeclaration(field) => {
                    let is_late = matches!(ast.node(field.fields),
                        Node::VariableDeclarationList(list) if list.late_keyword.is_some());
                    !is_late && field.static_keyword.is_none()
                }
                _ => false,
            });
        Self::within(names, fields, steps);
        steps.extend(others.into_iter().map(Step::Visit));
    }

    fn guarded(&mut self, node: Option<NodeId>) -> Vec<TokenId> {
        let mut names = Vec::new();
        let mut node = node;
        if let Some(Node::CaseClause(clause)) = node.map(|node| self.ast.node(node)) {
            node = Some(clause.guarded_pattern);
        }
        if let Some(Node::GuardedPattern(guarded)) = node.map(|node| self.ast.node(node)) {
            self.pattern(guarded.pattern, &mut names);
        }
        names
    }

    fn within(names: Vec<TokenId>, nodes: impl IntoIterator<Item = NodeId>, steps: &mut Vec<Step>) {
        steps.push(Step::Open(names));
        steps.extend(nodes.into_iter().map(Step::Visit));
        steps.push(Step::Close);
    }

    fn members(&mut self, members: NodeList, steps: &mut Vec<Step>) {
        let ast = self.ast;
        let mut shared: Vec<TokenId> = Vec::new();
        let mut known = HashSet::new();
        for &member in ast.list(members) {
            let (labels, value, statements) = match ast.node(member) {
                Node::SwitchCase(member) => {
                    (member.labels, Some(member.expression), member.statements)
                }
                Node::SwitchPatternCase(member) => (
                    member.labels,
                    Some(member.guarded_pattern),
                    member.statements,
                ),
                Node::SwitchDefault(member) => (member.labels, None, member.statements),
                _ => continue,
            };
            steps.extend(ast.list(labels).iter().copied().map(Step::Visit));
            let own = self.guarded(value);
            for &name in &own {
                if known.insert(ast.lexeme(name)) {
                    shared.push(name);
                } else {
                    _ = self.bindings.joined.insert(name);
                }
            }
            Self::within(own, value, steps);
            if !statements.is_empty() {
                let mut names = Vec::new();
                self.statements(statements, &mut names);
                known.clear();
                steps.push(Step::Open(std::mem::take(&mut shared)));
                Self::within(names, ast.list(statements).iter().copied(), steps);
                steps.push(Step::Close);
            }
        }
    }

    fn loop_parts(&mut self, parts: NodeId, body: NodeId, steps: &mut Vec<Step>) {
        let ast = self.ast;
        let mut names = Vec::new();
        match ast.node(parts) {
            Node::ForPartsWithDeclarations(declarations) => {
                self.variables(declarations.variables, &mut names);
                Self::within(names, [parts, body], steps);
            }
            Node::ForPartsWithPattern(pattern) => {
                if let Node::PatternVariableDeclaration(declaration) = ast.node(pattern.variables) {
                    self.pattern(declaration.pattern, &mut names);
                }
                Self::within(names, [parts, body], steps);
            }
            Node::ForEachPartsWithDeclaration(each) => {
                self.declare(each.loop_variable);
                if let Node::DeclaredIdentifier(variable) = ast.node(each.loop_variable)
                    && self.is_visible(variable.name)
                {
                    names.push(variable.name);
                }
                steps.push(Step::Visit(each.iterable));
                Self::within(names, [body], steps);
            }
            Node::ForEachPartsWithPattern(each) => {
                self.pattern(each.pattern, &mut names);
                steps.push(Step::Visit(each.iterable));
                Self::within(names, [each.pattern, body], steps);
            }
            _ => steps.extend([Step::Visit(parts), Step::Visit(body)]),
        }
    }

    fn conditional(
        &mut self,
        node: NodeId,
        case: Option<NodeId>,
        then: NodeId,
        steps: &mut Vec<Step>,
    ) {
        let Some(case) = case else {
            self.children(node, None, steps);
            return;
        };
        let names = self.guarded(Some(case));
        let ast = self.ast;
        ast.for_each_child(node, &mut |child| {
            if child == case {
                Self::within(names.clone(), [case, then], steps);
            } else if child != then {
                steps.push(Step::Visit(child));
            }
        });
    }

    fn children(&self, node: NodeId, body: Option<(NodeId, Vec<TokenId>)>, steps: &mut Vec<Step>) {
        self.ast.for_each_child(node, &mut |child| match &body {
            Some((inner, names)) if *inner == child => {
                Self::within(names.clone(), [child], steps);
            }
            _ => steps.push(Step::Visit(child)),
        });
    }

    fn function(
        &self,
        node: NodeId,
        types: Option<NodeId>,
        list: Option<NodeId>,
        body: NodeId,
        steps: &mut Vec<Step>,
    ) {
        steps.push(Step::Open(self.type_parameters(types)));
        self.children(node, Some((body, self.parameters(list, true))), steps);
        steps.push(Step::Close);
    }

    fn declare(&mut self, node: NodeId) {
        let ast = self.ast;
        let name = match ast.node(node) {
            Node::VariableDeclaration(variable) => {
                if let Some(list) = ast.parent(node) {
                    _ = self.bindings.declarations.insert(variable.name, list);
                    _ = self.bindings.variables.insert(variable.name, node);
                }
                return;
            }
            Node::RegularFormalParameter(parameter) => match parameter.name {
                Some(name) => name,
                None => return,
            },
            Node::FieldFormalParameter(parameter) => parameter.name,
            Node::SuperFormalParameter(parameter) => parameter.name,
            Node::DeclaredIdentifier(variable) => variable.name,
            Node::DeclaredVariablePattern(variable) => variable.name,
            Node::FunctionDeclaration(function) => function.name,
            _ => return,
        };
        _ = self.bindings.declarations.insert(name, node);
    }

    fn visit(&mut self, node: NodeId, steps: &mut Vec<Step>) {
        self.declare(node);
        let ast = self.ast;
        match ast.node(node) {
            Node::SimpleIdentifier(_) => self.reference(node),
            Node::AssignedVariablePattern(pattern) => {
                if let Some(&target) = self
                    .names
                    .get(ast.lexeme(pattern.name))
                    .and_then(|names| names.last())
                {
                    _ = self.bindings.targets.insert(node, target);
                    self.bindings.patterns.entry(target).or_default().push(node);
                    _ = self.bindings.writes.insert(target);
                }
            }
            Node::Block(block) => {
                let mut names = Vec::new();
                self.statements(block.statements, &mut names);
                Self::within(names, ast.list(block.statements).iter().copied(), steps);
            }
            Node::SwitchStatement(statement) => {
                steps.push(Step::Visit(statement.expression));
                self.members(statement.members, steps);
            }
            Node::SwitchExpressionCase(case) => {
                let names = self.guarded(Some(case.guarded_pattern));
                Self::within(names, [case.guarded_pattern, case.expression], steps);
            }
            Node::IfStatement(statement) => {
                self.conditional(node, statement.case_clause, statement.then_statement, steps);
            }
            Node::IfElement(element) => {
                self.conditional(node, element.case_clause, element.then_element, steps);
            }
            Node::ForStatement(statement) => {
                self.loop_parts(statement.for_loop_parts, statement.body, steps);
            }
            Node::ForElement(element) => {
                self.loop_parts(element.for_loop_parts, element.body, steps);
            }
            Node::CatchClause(clause) => {
                let names = [clause.exception_parameter, clause.stack_trace_parameter]
                    .into_iter()
                    .flatten()
                    .filter_map(|parameter| match ast.node(parameter) {
                        Node::CatchClauseParameter(parameter) => Some(parameter.name),
                        _ => None,
                    })
                    .filter(|&name| self.is_visible(name))
                    .collect();
                self.children(node, Some((clause.body, names)), steps);
            }
            Node::FunctionExpression(function) => self.function(
                node,
                function.type_parameters,
                function.parameters,
                function.body,
                steps,
            ),
            Node::MethodDeclaration(method) => self.function(
                node,
                method.type_parameters,
                method.parameters,
                method.body,
                steps,
            ),
            Node::ConstructorDeclaration(constructor) => {
                let list = Some(constructor.parameters);
                let initializers = ast.list(constructor.initializers).iter().copied();
                steps.push(Step::Visit(constructor.parameters));
                Self::within(self.parameters(list, true), initializers, steps);
                Self::within(self.parameters(list, false), [constructor.body], steps);
            }
            Node::PrimaryConstructorBody(primary) => {
                let initializers = ast.list(primary.initializers).iter().copied();
                Self::within(self.primary_parameters(node, true), initializers, steps);
                Self::within(self.primary_parameters(node, false), [primary.body], steps);
            }
            Node::BlockClassBody(body) => self.class_members(&[], body.members, steps),
            Node::BlockEnumBody(body) => {
                self.class_members(ast.list(body.constants), body.members, steps);
            }
            _ => self.children(node, None, steps),
        }
    }

    fn reference(&mut self, node: NodeId) {
        let Some(&target) = self
            .names
            .get(self.ast.text(node))
            .and_then(|names| names.last())
        else {
            return;
        };
        if !scope::is_reference(self.ast, node) {
            return;
        }
        _ = self.bindings.targets.insert(node, target);
        self.bindings.uses.entry(target).or_default().push(node);
        if is_written(self.ast, node) {
            _ = self.bindings.writes.insert(target);
        }
    }

    fn run(mut self) -> Bindings {
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Visit(node) => {
                    let mut steps = Vec::new();
                    self.visit(node, &mut steps);
                    self.steps.extend(steps.into_iter().rev());
                }
                Step::Open(names) => self.open(names),
                Step::Close => self.close(),
            }
        }
        self.bindings
    }
}

impl Linter<'_> {
    pub(super) fn bindings(&self) -> &Bindings {
        self.bindings.get_or_init(|| {
            let binder = Binder {
                ast: self.ast,
                has_wildcards: self.language_version >= WILDCARDS,
                names: HashMap::new(),
                scopes: Vec::new(),
                steps: vec![Step::Visit(self.ast.root)],
                bindings: Bindings::default(),
            };
            binder.run()
        })
    }
}
