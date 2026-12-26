use super::expressions::is_below_if_null;
use super::{Edits, Owners};
use crate::ast::{Ast, ListLiteral, Node, NodeId, SetOrMapLiteral};
use crate::lint::fix::Edit;
use crate::lint::scope::{self, Declaration};
use crate::lint::{Finding, Linter};
use crate::token::{TokenId, TokenKind};

struct PlainVariable {
    ty: Option<NodeId>,
    is_promoted: bool,
    is_dynamic: bool,
}

fn outranks_if_null(node: &Node, ast: &Ast) -> bool {
    match node {
        Node::BinaryExpression(binary) => ast.kind(binary.operator) != TokenKind::QuestionQuestion,
        Node::ParenthesizedExpression(_) => false,
        _ => node.is_expression() && !is_below_if_null(node),
    }
}

impl Linter<'_> {
    fn has_written_arguments(&self, ty: Option<NodeId>) -> bool {
        let ast = self.ast;
        ty.is_some_and(
            |ty| matches!(ast.node(ty), Node::NamedType(ty) if ty.type_arguments.is_some()),
        )
    }

    fn is_wide(&self, ty: Option<NodeId>) -> bool {
        let ast = self.ast;
        ty.is_none_or(|ty| {
            matches!(ast.node(ty), Node::NamedType(ty)
                if matches!(ast.lexeme(ty.name), "dynamic" | "Object" | "FutureOr"))
        })
    }

    fn written_result(&self, node: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let function = self.ancestor(node, |node| {
            matches!(
                node,
                Node::FunctionExpression(_) | Node::MethodDeclaration(_)
            )
        })?;
        let declared = match ast.node(function) {
            Node::FunctionExpression(_) => ast.parent(function)?,
            _ => function,
        };
        match ast.node(declared) {
            Node::FunctionDeclaration(function) => function.return_type,
            Node::MethodDeclaration(method) => method.return_type,
            _ => None,
        }
    }

    fn gives_a_type(&self, value: NodeId) -> bool {
        let ast = self.ast;
        let (mut in_collection, mut in_call) = (false, false);
        let mut from = value;
        for node in self.ancestors(value) {
            let child = std::mem::replace(&mut from, node);
            let is_unclear = |ty: Option<NodeId>| {
                if in_collection {
                    !self.has_written_arguments(ty)
                } else {
                    self.is_wide(ty) && (in_call || ty.is_none())
                }
            };
            match ast.node(node) {
                Node::ParenthesizedExpression(_)
                | Node::NamedArgument(_)
                | Node::SpreadElement(_)
                | Node::NullAwareElement(_)
                | Node::MapLiteralEntry(_)
                | Node::PostfixExpression(_)
                | Node::AwaitExpression(_) => {}
                Node::ConditionalExpression(parent) if parent.condition != child => {}
                Node::IfElement(parent) if parent.expression != child => {}
                Node::ForElement(parent) if parent.body == child => {}
                Node::BinaryExpression(parent)
                    if ast.kind(parent.operator) == TokenKind::QuestionQuestion => {}
                Node::ListLiteral(ListLiteral { type_arguments, .. })
                | Node::SetOrMapLiteral(SetOrMapLiteral { type_arguments, .. }) => {
                    if in_collection || type_arguments.is_some() {
                        return in_collection;
                    }
                    in_collection = true;
                }
                Node::ArgumentList(_) if in_collection || in_call => return true,
                Node::ArgumentList(_) => in_call = true,
                Node::MethodInvocation(call) if call.argument_list == child => {
                    if call.type_arguments.is_some() {
                        return false;
                    }
                }
                Node::InstanceCreationExpression(_) => {}
                Node::FunctionExpressionInvocation(call) if call.argument_list == child => {}
                Node::MethodInvocation(_)
                | Node::PropertyAccess(_)
                | Node::BinaryExpression(_)
                | Node::PrefixExpression(_)
                | Node::AsExpression(_)
                | Node::IsExpression(_)
                | Node::AssignmentExpression(_)
                | Node::ConstructorFieldInitializer(_) => return in_collection || in_call,
                Node::IndexExpression(parent) if parent.index == child => return false,
                Node::CascadeExpression(cascade) => return cascade.target == child,
                Node::VariableDeclaration(_) => {
                    let list = ast.parent(node).map(|list| ast.node(list));
                    return match list {
                        Some(Node::VariableDeclarationList(list)) => is_unclear(list.ty),
                        _ => true,
                    };
                }
                Node::ReturnStatement(_)
                | Node::ExpressionFunctionBody(_)
                | Node::YieldStatement(_) => return is_unclear(self.written_result(node)),
                Node::ConditionalExpression(_)
                | Node::ExpressionStatement(_)
                | Node::IfElement(_)
                | Node::IfStatement(_)
                | Node::InterpolationExpression(_)
                | Node::ThrowExpression(_)
                | Node::WhileStatement(_) => return in_collection,
                _ => return true,
            }
        }
        true
    }

    fn loop_variable(&self, node: NodeId, name: TokenId) -> Option<NodeId> {
        let ast = self.ast;
        self.ancestors(node).find_map(|node| {
            let parts = match ast.node(node) {
                Node::ForStatement(statement) => statement.for_loop_parts,
                Node::ForElement(element) => element.for_loop_parts,
                _ => return None,
            };
            let Node::ForEachPartsWithDeclaration(each) = ast.node(parts) else {
                return None;
            };
            matches!(ast.node(each.loop_variable), Node::DeclaredIdentifier(variable)
                if variable.name == name)
            .then_some(each.loop_variable)
        })
    }

    fn plain_variable(&self, node: NodeId) -> Option<PlainVariable> {
        let ast = self.ast;
        let (name, is_own) = match ast.node(node) {
            Node::SimpleIdentifier(identifier) => (identifier.token, false),
            Node::PropertyAccess(access)
                if ast.kind(access.operator) == TokenKind::Period
                    && access.target.is_some_and(|target| {
                        matches!(ast.node(target), Node::ThisExpression(_))
                    }) =>
            {
                (ast.begin(access.property_name), true)
            }
            _ => return None,
        };
        let found = if is_own {
            let body = self.ancestor(node, |node| {
                matches!(node, Node::BlockClassBody(_) | Node::BlockEnumBody(_))
            })?;
            let members = match ast.node(body) {
                Node::BlockClassBody(body) => body.members,
                Node::BlockEnumBody(body) => body.members,
                _ => return None,
            };
            let fields = self.fields(members);
            let field = fields
                .iter()
                .find(|field| ast.lexeme(field.name) == ast.lexeme(name))?;
            (ast.parent(field.list)?, field.name)
        } else if let Some(target) = self.bindings().target(node) {
            let declared = self
                .bindings()
                .declaration(target)
                .or_else(|| self.loop_variable(node, target))?;
            let ty = match ast.node(declared) {
                Node::VariableDeclarationList(list) => list.ty,
                Node::RegularFormalParameter(formal) => {
                    formal.ty.filter(|_| formal.function_typed_suffix.is_none())
                }
                Node::DeclaredIdentifier(variable) => variable.ty,
                Node::DeclaredVariablePattern(variable) => variable.ty,
                _ => return None,
            };
            let is_parameter = matches!(ast.node(declared), Node::RegularFormalParameter(_));
            return Some(PlainVariable {
                ty,
                is_promoted: true,
                is_dynamic: ty.map_or(is_parameter, |ty| ast.text(ty) == "dynamic"),
            });
        } else {
            match self.resolve(node, ast.lexeme(name))? {
                Declaration::Member(member, name) => (member, name),
                Declaration::TopLevel(variable, name) => (ast.parent(ast.parent(variable)?)?, name),
                _ => return None,
            }
        };
        let list = match ast.node(found.0) {
            Node::FieldDeclaration(field)
                if field.abstract_keyword.is_none() && field.external_keyword.is_none() =>
            {
                field.fields
            }
            Node::TopLevelVariableDeclaration(variable) if variable.external_keyword.is_none() => {
                variable.variables
            }
            _ => return None,
        };
        let Node::VariableDeclarationList(list) = ast.node(list) else {
            return None;
        };
        Some(PlainVariable {
            ty: list.ty,
            is_promoted: self.is_final(list.keyword) && ast.lexeme(found.1).starts_with('_'),
            is_dynamic: list.ty.is_some_and(|ty| ast.text(ty) == "dynamic"),
        })
    }

    fn has_written_context(&self, value: NodeId) -> bool {
        let ast = self.ast;
        let mut parent = ast.parent(value);
        while let Some(node) = parent
            && matches!(ast.node(node), Node::ParenthesizedExpression(_))
        {
            parent = ast.parent(node);
        }
        let ty = parent.and_then(|parent| match ast.node(parent) {
            Node::VariableDeclaration(_) => match ast.node(ast.parent(parent)?) {
                Node::VariableDeclarationList(list) => list.ty,
                _ => None,
            },
            Node::AssignmentExpression(assignment)
                if ast.kind(assignment.operator) == TokenKind::Eq =>
            {
                self.plain_variable(assignment.left_hand_side)?.ty
            }
            Node::ReturnStatement(_) | Node::ExpressionFunctionBody(_) => {
                self.written_result(parent)
            }
            _ => None,
        });
        !self.is_wide(ty)
    }

    pub(super) fn is_unchecked(&self, node: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(node) {
            Node::ParenthesizedExpression(inner) => self.is_unchecked(inner.expression),
            Node::BinaryExpression(binary) => {
                self.is_unchecked(binary.left_operand) || self.is_unchecked(binary.right_operand)
            }
            Node::ConditionalExpression(conditional) => {
                self.is_unchecked(conditional.then_expression)
                    || self.is_unchecked(conditional.else_expression)
            }
            _ => self
                .plain_variable(node)
                .is_some_and(|variable| variable.is_dynamic),
        }
    }

    fn is_integral(&self, ty: Option<NodeId>) -> bool {
        let ast = self.ast;
        ty.is_some_and(|ty| {
            matches!(ast.node(ty), Node::NamedType(ty)
                if ty.import_prefix.is_none()
                    && matches!(ast.lexeme(ty.name), "int" | "num"))
        })
    }

    fn means_the_same(&self, default: NodeId, is_integral: bool) -> bool {
        let ast = self.ast;
        match ast.node(default) {
            Node::AdjacentStrings(_)
            | Node::BooleanLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::NullLiteral(_)
            | Node::PrefixedIdentifier(_)
            | Node::SimpleIdentifier(_)
            | Node::SimpleStringLiteral(_)
            | Node::StringInterpolation(_)
            | Node::ThisExpression(_)
            | Node::ThrowExpression(_) => true,
            Node::PropertyAccess(access) => access
                .target
                .is_some_and(|target| matches!(ast.node(target), Node::ThisExpression(_))),
            Node::IntegerLiteral(_) => is_integral,
            Node::ListLiteral(literal) => literal.type_arguments.is_some(),
            Node::SetOrMapLiteral(literal) => literal.type_arguments.is_some(),
            Node::InstanceCreationExpression(creation) => creation.keyword.is_some_and(|_| {
                matches!(ast.node(creation.constructor_name), Node::ConstructorName(name)
                    if self.has_written_arguments(Some(name.ty)))
            }),
            Node::ParenthesizedExpression(inner) => {
                self.means_the_same(inner.expression, is_integral)
            }
            Node::PrefixExpression(prefix) => self.means_the_same(prefix.operand, is_integral),
            Node::AssignmentExpression(assignment) => {
                self.means_the_same(assignment.right_hand_side, is_integral)
            }
            Node::BinaryExpression(binary) => {
                self.means_the_same(binary.left_operand, is_integral)
                    && self.means_the_same(binary.right_operand, is_integral)
            }
            Node::ConditionalExpression(conditional) => {
                self.means_the_same(conditional.then_expression, is_integral)
                    && self.means_the_same(conditional.else_expression, is_integral)
            }
            _ => false,
        }
    }

    fn is_settled(&self, node: NodeId) -> bool {
        matches!(
            self.ast.node(node),
            Node::IntegerLiteral(_)
                | Node::SimpleStringLiteral(_)
                | Node::SuperExpression(_)
                | Node::ThisExpression(_)
        ) || self.is_type(node)
            || self.plain_variable(node).is_some()
    }

    fn is_read_once(&self, left: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(left) {
            Node::SimpleIdentifier(_) => true,
            Node::PrefixedIdentifier(access) => self.is_settled(access.prefix),
            Node::PropertyAccess(access) => {
                ast.kind(access.operator) == TokenKind::Period
                    && access.target.is_some_and(|target| self.is_settled(target))
            }
            Node::IndexExpression(index) => {
                index.question.is_none()
                    && index.target.is_some_and(|target| self.is_settled(target))
                    && self.is_settled(index.index)
            }
            _ => false,
        }
    }

    pub(super) fn conditional_assignment(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_if = |node: &Node| matches!(node, Node::IfStatement(_));
        let node = owners.exact(ast, finding, is_if)?;
        let Node::IfStatement(statement) = ast.node(node) else {
            return None;
        };
        let then = self.only_statement(statement.then_statement)?;
        let Node::ExpressionStatement(then) = ast.node(then) else {
            return None;
        };
        let Node::AssignmentExpression(assignment) = ast.node(then.expression) else {
            return None;
        };
        let (left, right) = (assignment.left_hand_side, assignment.right_hand_side);
        if ast.kind(assignment.operator) != TokenKind::Eq || !self.is_read_once(left) {
            return None;
        }
        let new = format!("{} ??= {};", ast.text(left), ast.text(right));
        Some(vec![Edit::replace(finding.start, finding.end, new)])
    }

    pub(super) fn if_null(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_conditional = |node: &Node| matches!(node, Node::ConditionalExpression(_));
        let node = owners.exact(ast, finding, is_conditional)?;
        let Node::ConditionalExpression(conditional) = ast.node(node) else {
            return None;
        };
        let Node::BinaryExpression(check) = ast.node(conditional.condition) else {
            return None;
        };
        let parent = ast.parent(node)?;
        if self.gives_a_type(node) {
            return None;
        }
        let (then, other) = (conditional.then_expression, conditional.else_expression);
        let (value, default) = if ast.kind(check.operator) == TokenKind::EqEq {
            (other, then)
        } else {
            (then, other)
        };
        let variable = self.plain_variable(value)?;
        if !self.has_written_context(node)
            && !self.means_the_same(default, self.is_integral(variable.ty))
        {
            return None;
        }
        let mut new = ast.text(value).to_owned();
        if !matches!(ast.node(default), Node::NullLiteral(_)) {
            let default = if is_below_if_null(ast.node(default)) {
                format!("({})", ast.text(default))
            } else {
                ast.text(default).to_owned()
            };
            new = format!("{new} ?? {default}");
            if outranks_if_null(ast.node(parent), ast) {
                new = format!("({new})");
            }
        }
        Some(vec![Edit::replace(finding.start, finding.end, new)])
    }

    pub(super) fn without_null(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_if_null = |node: NodeId| {
            matches!(ast.node(node), Node::BinaryExpression(binary)
                if ast.kind(binary.operator) == TokenKind::QuestionQuestion)
        };
        let operand = owners.exact(ast, finding, |_| true)?;
        let chain = std::iter::successors(Some(operand), |&node| ast.parent(node))
            .skip_while(|&node| !is_if_null(node))
            .take_while(|&node| is_if_null(node))
            .last()?;
        let mut operands = Vec::new();
        let mut open = vec![chain];
        while let Some(node) = open.pop() {
            match ast.node(node) {
                Node::BinaryExpression(binary) if is_if_null(node) => {
                    open.extend([binary.right_operand, binary.left_operand]);
                }
                _ => operands.push(node),
            }
        }
        let kept = operands.iter().position(|&operand| !self.is_null(operand));
        let kept = kept.unwrap_or(operands.len() - 1);
        let ends_with_null = self.is_null(*operands.last()?);
        if ends_with_null && kept + 1 < operands.len() && self.gives_a_type(chain) {
            return None;
        }
        let mut edits = Vec::new();
        for (index, &operand) in operands.iter().enumerate() {
            if index < kept {
                let next = ast.offset(operands[index + 1]);
                edits.push(Edit::delete(ast.offset(operand), next));
            } else if index > kept && self.is_null(operand) {
                let before = ast.end_offset(operands[index - 1]);
                edits.push(Edit::delete(before, ast.end_offset(operand)));
            }
        }
        Some(edits)
    }

    fn is_still(&self, node: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(node) {
            Node::SimpleStringLiteral(_)
            | Node::IntegerLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::BooleanLiteral(_)
            | Node::SymbolLiteral(_) => true,
            Node::SimpleIdentifier(_) => match self.bindings().target(node) {
                Some(target) => !matches!(
                    self.bindings().declaration(target).map(|list| ast.node(list)),
                    Some(Node::VariableDeclarationList(list)) if list.late_keyword.is_some()
                ),
                None => self.is_constant(node) == Some(true),
            },
            Node::PrefixedIdentifier(_) => self.is_constant(node) == Some(true),
            Node::AdjacentStrings(node) => {
                let mut strings = ast.list(node.strings).iter();
                strings.all(|&string| self.is_still(string))
            }
            _ => false,
        }
    }

    fn has_typed_pattern(&self, clause: NodeId) -> bool {
        let mut is_typed = false;
        scope::walk(self.ast, clause, &mut |node| {
            is_typed |= matches!(self.ast.node(node), Node::DeclaredVariablePattern(variable)
                if variable.ty.is_some());
        });
        is_typed
    }

    pub(super) fn null_aware_element(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, node) = owners.owner(finding)?;
        let Node::IfElement(element) = ast.node(node) else {
            return None;
        };
        let then = element.then_element;
        let is_checked = |value: NodeId| match element.case_clause {
            Some(clause) => self.is_null_checked_variable(clause, value),
            None => self.is_null_checked(element.expression, value),
        };
        let (value, mark, mut edits) = match ast.node(then) {
            Node::MapLiteralEntry(entry) if is_checked(entry.key) => {
                let name = ast.lexeme(ast.begin(entry.key));
                if self.mentions(entry.value, name) {
                    return None;
                }
                (entry.key, "?", Vec::new())
            }
            Node::MapLiteralEntry(entry) => {
                if !self.is_still(entry.key)
                    || self.mentions(entry.key, ast.lexeme(ast.begin(entry.value)))
                {
                    return None;
                }
                let start = ast.offset(entry.key);
                (entry.value, "?", vec![Edit::delete(finding.start, start)])
            }
            Node::SpreadElement(spread) => (spread.expression, "...?", Vec::new()),
            _ => (then, "?", Vec::new()),
        };
        let start = if edits.is_empty() {
            finding.start
        } else {
            ast.offset(value)
        };
        if let Some(clause) = element.case_clause {
            if self.has_typed_pattern(clause) {
                return None;
            }
            let checked = ast.text(element.expression);
            let new = format!("{mark}{checked}");
            edits.push(Edit::replace(start, ast.end_offset(value), new));
            return Some(edits);
        }
        let operand = match ast.node(value) {
            Node::PostfixExpression(value) => value.operand,
            _ => value,
        };
        let is_promoted = self.plain_variable(operand)?.is_promoted || operand != value;
        if !is_promoted && self.gives_a_type(node) {
            return None;
        }
        let new = format!("{mark}{}", ast.text(operand));
        edits.push(Edit::replace(start, ast.end_offset(value), new));
        Some(edits)
    }
}
