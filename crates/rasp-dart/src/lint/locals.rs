use super::Linter;
use super::names::is_just_underscores;
use super::references::WILDCARDS;
use super::scope::{self, Declaration};
use crate::ast::{
    FieldDeclaration, Node, NodeId, NodeList, ParameterKind, PostfixExpression, PrefixExpression,
    VariableDeclarationList,
};
use crate::token::{TokenId, TokenKind};

const FINAL_LOCALS: &str = "prefer_final_locals";
const FINAL_IN_FOR_EACH: &str = "prefer_final_in_for_each";
const PARAMETER_ASSIGNMENTS: &str = "parameter_assignments";
const UNUSED_PARAMETERS: &str = "avoid_unused_constructor_parameters";
const JOIN_RETURN: &str = "join_return_with_assignment";

impl Linter<'_> {
    pub(super) fn locals(&mut self, node: NodeId) {
        match self.ast.node(node) {
            Node::VariableDeclarationList(list) if self.is_enabled(FINAL_LOCALS) => {
                self.final_variables(node, list);
            }
            Node::DeclaredVariablePattern(_) if self.is_enabled(FINAL_LOCALS) => {
                self.final_pattern_variable(node);
            }
            Node::PatternVariableDeclaration(_) if self.is_enabled(FINAL_LOCALS) => {
                self.final_pattern(node);
            }
            Node::ForEachPartsWithDeclaration(parts) if self.is_enabled(FINAL_IN_FOR_EACH) => {
                self.final_loop_variable(node, parts.loop_variable);
            }
            Node::ForEachPartsWithPattern(parts) if self.is_enabled(FINAL_IN_FOR_EACH) => {
                if !self.is_final(Some(parts.keyword)) {
                    self.final_loop_pattern(node, parts.pattern);
                }
            }
            Node::ConstructorDeclaration(constructor) => {
                self.assigned_parameters(constructor.parameters, constructor.body);
                if self.is_enabled(UNUSED_PARAMETERS)
                    && constructor.augment_keyword.is_none()
                    && constructor.external_keyword.is_none()
                    && constructor.redirected_constructor.is_none()
                {
                    self.unread_parameters(constructor.parameters);
                }
            }
            Node::PrimaryConstructorDeclaration(primary) => {
                if let Some(Node::PrimaryConstructorBody(body)) =
                    self.primary_body(node).map(|body| self.ast.node(body))
                {
                    self.assigned_parameters(primary.formal_parameters, body.body);
                }
                if self.is_enabled(UNUSED_PARAMETERS) {
                    self.unread_parameters(primary.formal_parameters);
                }
            }
            Node::MethodDeclaration(method) => {
                if let Some(list) = method.parameters {
                    self.assigned_parameters(list, method.body);
                }
            }
            Node::FunctionExpression(function) => {
                if let Some(list) = function.parameters {
                    self.assigned_parameters(list, function.body);
                }
            }
            Node::Block(block) if self.is_enabled(JOIN_RETURN) => {
                self.returned_assignment(block.statements);
            }
            _ => {}
        }
    }

    fn is_in_body(&self, node: NodeId) -> bool {
        self.ancestors(node).any(|ancestor| {
            matches!(
                self.ast.node(ancestor),
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_)
            )
        })
    }

    fn final_variables(&mut self, node: NodeId, list: &VariableDeclarationList) {
        const MESSAGE: &str = "Local variables should be final.";
        let ast = self.ast;
        let is_fixed = list.keyword.is_some_and(|keyword| {
            matches!(ast.kind(keyword), TokenKind::KwFinal | TokenKind::KwConst)
        });
        let is_local = ast.parent(node).is_some_and(|parent| {
            matches!(
                ast.node(parent),
                Node::VariableDeclarationStatement(_) | Node::ForPartsWithDeclarations(_)
            )
        });
        if is_fixed || !is_local {
            return;
        }
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(variable) = ast.node(variable) else {
                return;
            };
            let is_wildcard =
                self.language_version >= WILDCARDS && ast.lexeme(variable.name) == "_";
            if variable.initializer.is_none()
                || is_wildcard
                || self.bindings().is_changed(variable.name)
            {
                return;
            }
        }
        if !self.is_in_body(node) {
            return;
        }
        if let Some(keyword) = list.keyword {
            self.report_token(FINAL_LOCALS, keyword, MESSAGE);
        } else if let Some(ty) = list.ty {
            self.report_node(FINAL_LOCALS, ty, MESSAGE);
        }
    }

    fn final_pattern_variable(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::DeclaredVariablePattern(pattern) = ast.node(node) else {
            return;
        };
        if self.is_final(pattern.keyword) {
            return;
        }
        let mut in_body = false;
        let mut in_case = false;
        let mut loop_pattern = None;
        for ancestor in self.ancestors(node) {
            match ast.node(ancestor) {
                Node::PatternVariableDeclaration(_) => return,
                Node::SwitchExpressionCase(_) if !in_body => return,
                Node::CaseClause(_) => in_case |= !in_body,
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => in_body = true,
                Node::ForEachPartsWithPattern(parts) if loop_pattern.is_none() => {
                    if self.is_final(Some(parts.keyword)) {
                        return;
                    }
                    loop_pattern = Some(ancestor);
                }
                _ => {}
            }
        }
        if !in_body {
            return;
        }
        let is_changed = match loop_pattern.filter(|_| !in_case) {
            Some(parts) => self.changes_a_variable_of(parts),
            None => {
                let bindings = self.bindings();
                bindings.is_joined(pattern.name) || bindings.is_changed(pattern.name)
            }
        };
        if !is_changed {
            self.report_node(FINAL_LOCALS, node, "Local variables should be final.");
        }
    }

    fn changes_a_variable_of(&self, node: NodeId) -> bool {
        if let Some(&known) = self.changed_patterns.borrow().get(&node) {
            return known;
        }
        let ast = self.ast;
        let bindings = self.bindings();
        let mut is_changed = false;
        scope::walk(ast, node, &mut |node| {
            is_changed |= matches!(ast.node(node), Node::DeclaredVariablePattern(variable)
                if bindings.is_changed(variable.name));
        });
        _ = self.changed_patterns.borrow_mut().insert(node, is_changed);
        is_changed
    }

    fn final_pattern(&mut self, node: NodeId) {
        const MESSAGE: &str = "Local variables should be final.";
        let ast = self.ast;
        let Node::PatternVariableDeclaration(declaration) = ast.node(node) else {
            return;
        };
        if self.is_final(Some(declaration.keyword)) || !self.is_in_body(node) {
            return;
        }
        let in_case = self
            .ancestors(node)
            .any(|ancestor| matches!(ast.node(ancestor), Node::CaseClause(_)));
        if in_case {
            self.report_node(FINAL_LOCALS, node, MESSAGE);
        } else if !self.changes_a_variable_of(node) && !self.has_only_wildcards(declaration.pattern)
        {
            self.report_token(FINAL_LOCALS, declaration.keyword, MESSAGE);
        }
    }

    fn has_only_wildcards(&self, pattern: NodeId) -> bool {
        let ast = self.ast;
        let all = |nodes: NodeList| {
            ast.list(nodes)
                .iter()
                .all(|&node| self.has_only_wildcards(node))
        };
        match ast.node(pattern) {
            Node::ListPattern(pattern) => all(pattern.elements),
            Node::MapPattern(pattern) => ast.list(pattern.elements).iter().all(|&element| {
                matches!(ast.node(element), Node::MapPatternEntry(entry)
                    if matches!(ast.node(entry.value), Node::WildcardPattern(_)))
            }),
            Node::ObjectPattern(pattern) => all(pattern.fields),
            Node::RecordPattern(pattern) => all(pattern.fields),
            Node::PatternField(field) => self.has_only_wildcards(field.pattern),
            Node::ParenthesizedPattern(inner) => self.has_only_wildcards(inner.pattern),
            Node::WildcardPattern(_) => true,
            _ => false,
        }
    }

    fn final_loop_variable(&mut self, node: NodeId, variable: NodeId) {
        let ast = self.ast;
        let Node::DeclaredIdentifier(variable) = ast.node(variable) else {
            return;
        };
        if self.is_final(variable.keyword)
            || self.bindings().is_changed(variable.name)
            || !self.is_in_body(node)
        {
            return;
        }
        let name = ast.lexeme(variable.name);
        self.report_token(
            FINAL_IN_FOR_EACH,
            variable.name,
            format!("The variable '{name}' should be final."),
        );
    }

    fn final_loop_pattern(&mut self, node: NodeId, pattern: NodeId) {
        let ast = self.ast;
        let parts = match ast.node(pattern) {
            Node::RecordPattern(pattern) => pattern.fields,
            Node::ObjectPattern(pattern) => pattern.fields,
            Node::ListPattern(pattern) => pattern.elements,
            Node::MapPattern(pattern) => pattern.elements,
            _ => return,
        };
        let is_unchanged = |&part: &NodeId| {
            let inner = match ast.node(part) {
                Node::PatternField(field) => field.pattern,
                Node::MapPatternEntry(entry) => entry.value,
                _ => part,
            };
            matches!(ast.node(inner), Node::DeclaredVariablePattern(variable)
                if !self.bindings().is_changed(variable.name))
        };
        if ast.list(parts).iter().all(is_unchanged) && self.is_in_body(node) {
            self.report_node(FINAL_IN_FOR_EACH, pattern, "The pattern should be final.");
        }
    }

    fn assigned_parameters(&mut self, list: NodeId, body: NodeId) {
        if !self.is_enabled(PARAMETER_ASSIGNMENTS) {
            return;
        }
        let ast = self.ast;
        let Node::FormalParameterList(list) = ast.node(list) else {
            return;
        };
        for &parameter in ast.list(list.parameters) {
            let (kind, clause) = match ast.node(parameter) {
                Node::RegularFormalParameter(formal) => (formal.kind, formal.default_clause),
                Node::FieldFormalParameter(formal) => (formal.kind, formal.default_clause),
                Node::SuperFormalParameter(formal) => (formal.kind, formal.default_clause),
                _ => continue,
            };
            let Some(name) = self.parameter_name(parameter) else {
                continue;
            };
            if !self.bindings().is_changed(name) {
                continue;
            }
            let is_optional = matches!(
                kind,
                ParameterKind::OptionalPositional | ParameterKind::OptionalNamed
            );
            for found in self.assignments_of(name, is_optional && clause.is_none(), body) {
                self.report_node(
                    PARAMETER_ASSIGNMENTS,
                    found,
                    format!(
                        "Invalid assignment to the parameter '{}'.",
                        ast.lexeme(name)
                    ),
                );
            }
        }
    }

    fn assignments_of(&self, name: TokenId, is_null: bool, body: NodeId) -> Vec<NodeId> {
        let ast = self.ast;
        let bindings = self.bindings();
        let assigns = |node: NodeId| {
            matches!(ast.node(node), Node::AssignmentExpression(assignment)
                if bindings.target(assignment.left_hand_side) == Some(name))
        };
        let is_visited = |node: NodeId| {
            for ancestor in self.ancestors(node) {
                if ancestor == body {
                    return true;
                }
                if matches!(ast.node(ancestor), Node::AssignmentExpression(_))
                    && !(is_null && assigns(ancestor))
                {
                    return false;
                }
            }
            false
        };
        let mut found = Vec::new();
        let mut was_assigned = false;
        for &identifier in bindings.uses(name) {
            let Some(parent) = ast.parent(identifier) else {
                continue;
            };
            let is_found = match ast.node(parent) {
                Node::AssignmentExpression(assignment)
                    if assignment.left_hand_side == identifier && is_visited(parent) =>
                {
                    let is_default =
                        is_null && ast.kind(assignment.operator) == TokenKind::QuestionQuestionEq;
                    !is_default || std::mem::replace(&mut was_assigned, true)
                }
                Node::PostfixExpression(_) | Node::PrefixExpression(_) => {
                    !is_null && super::bindings::is_written(ast, identifier) && is_visited(parent)
                }
                _ => false,
            };
            if is_found {
                found.push(parent);
            }
        }
        for &variable in bindings.patterns(name) {
            let mut ancestors = self.ancestors(variable);
            let pattern = ancestors.next().and_then(|parent| match ast.node(parent) {
                Node::PatternField(_) | Node::MapPatternEntry(_) => ancestors.next(),
                _ => Some(parent),
            });
            if let Some(pattern) = pattern
                && let Some(assignment) = ancestors.next()
                && matches!(ast.node(assignment), Node::PatternAssignment(_))
                && !matches!(ast.node(pattern), Node::ParenthesizedPattern(_))
                && is_visited(assignment)
            {
                found.push(pattern);
            }
        }
        found
    }

    fn unread_parameters(&mut self, list: NodeId) {
        let ast = self.ast;
        let Node::FormalParameterList(list) = ast.node(list) else {
            return;
        };
        for &parameter in ast.list(list.parameters) {
            let Node::RegularFormalParameter(formal) = ast.node(parameter) else {
                continue;
            };
            let Some(name) = formal.name else {
                continue;
            };
            let text = ast.lexeme(name);
            if self.is_declaring(parameter)
                || is_just_underscores(text)
                || !self.bindings().uses(name).is_empty()
                || self.is_deprecated(parameter)
            {
                continue;
            }
            self.report_node(
                UNUSED_PARAMETERS,
                parameter,
                format!("The parameter '{text}' is not used in the constructor."),
            );
        }
    }

    fn assigned(&self, statement: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let Node::ExpressionStatement(statement) = ast.node(statement) else {
            return None;
        };
        match ast.node(self.unparenthesized(statement.expression)) {
            Node::AssignmentExpression(assignment) => Some(assignment.left_hand_side),
            Node::PostfixExpression(PostfixExpression { operand, .. })
            | Node::PrefixExpression(PrefixExpression { operand, .. }) => {
                let is_prefixed = matches!(ast.node(*operand), Node::PrefixedIdentifier(_));
                (!is_prefixed).then_some(*operand)
            }
            _ => None,
        }
    }

    fn is_plain_field(&self, field: &FieldDeclaration, class: NodeId) -> Option<bool> {
        let Node::VariableDeclarationList(list) = self.ast.node(field.fields) else {
            return None;
        };
        if field.static_keyword.is_some() || !self.is_generic(class) {
            return Some(true);
        }
        list.ty.map(|ty| !self.has_type_parameter(ty))
    }

    fn is_plain_member(&self, member: NodeId) -> Option<bool> {
        match self.ast.node(member) {
            Node::FieldDeclaration(field) => self.is_plain_field(field, self.owner(member)?),
            Node::MethodDeclaration(method) => {
                let owner = self.owner(member)?;
                let accessors = self.members_named(owner, self.ast.lexeme(method.name));
                let is_generic = self.is_generic(owner);
                let is_plain = |&member: &NodeId| match self.ast.node(member) {
                    Node::MethodDeclaration(accessor) if accessor.property_keyword.is_some() => {
                        let mut parts = accessor.return_type.into_iter().chain(accessor.parameters);
                        !is_generic || !parts.any(|part| self.has_type_parameter(part))
                    }
                    _ => false,
                };
                Some(accessors.len() == 2 && accessors.iter().all(is_plain))
            }
            Node::RegularFormalParameter(field) => field.ty.map(|ty| !self.has_type_parameter(ty)),
            _ => None,
        }
    }

    fn has_one_variable(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let (target, name) = match ast.node(node) {
            Node::SimpleIdentifier(_) => {
                if self.bindings().target(node).is_some() {
                    return Some(true);
                }
                return match self.resolve(node, ast.text(node))? {
                    Declaration::Member(member, _) => self.is_plain_member(member),
                    Declaration::TopLevel(..) => Some(true),
                    _ => None,
                };
            }
            Node::PrefixedIdentifier(access) => (access.prefix, access.identifier),
            Node::PropertyAccess(access) => (access.target?, access.property_name),
            _ => return Some(true),
        };
        let class = match ast.node(target) {
            Node::SimpleIdentifier(_) if self.bindings().target(target).is_none() => self
                .top_level(ast.text(target))
                .filter(|&found| self.type_name_of(found).is_some()),
            _ => None,
        };
        let class = match class {
            Some(class) => class,
            None => self.top_level(self.value(target)?.name)?,
        };
        let member = self.member_named(class, ast.text(name))?;
        self.is_plain_member(member)
    }

    fn returned_assignment(&mut self, statements: NodeList) {
        let ast = self.ast;
        let [before @ .., assignment, last] = ast.list(statements) else {
            return;
        };
        let Node::ReturnStatement(last) = ast.node(*last) else {
            return;
        };
        let (Some(returned), Some(target)) = (last.expression, self.assigned(*assignment)) else {
            return;
        };
        let earlier = before.last().and_then(|&before| self.assigned(before));
        let is_repeated = earlier.is_some_and(|earlier| self.is_same_variable(target, earlier));
        if !is_repeated && self.is_same_variable(returned, target) {
            match self.has_one_variable(self.unparenthesized(target)) {
                Some(true) => self.report_node(
                    JOIN_RETURN,
                    *assignment,
                    "Assignment could be inlined in 'return' statement.",
                ),
                Some(false) => {}
                None => self.mark_uncertain(JOIN_RETURN, *assignment),
            }
        }
    }

    fn is_same_variable(&self, left: NodeId, right: NodeId) -> bool {
        let ast = self.ast;
        let (mut left, mut right) = (self.unparenthesized(left), self.unparenthesized(right));
        while let (Node::PropertyAccess(one), Node::PropertyAccess(other)) =
            (ast.node(left), ast.node(right))
        {
            let (Some(from), Some(to)) = (one.target, other.target) else {
                return false;
            };
            if ast.text(one.property_name) != ast.text(other.property_name) {
                return false;
            }
            (left, right) = (self.unparenthesized(from), self.unparenthesized(to));
        }
        self.is_same_identifier(left, right)
    }
}
