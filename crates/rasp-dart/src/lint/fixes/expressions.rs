use super::{Edits, Owners};
use crate::ast::{ListLiteral, Node, NodeId};
use crate::lint::fix::Edit;
use crate::lint::ignore::Ignored;
use crate::lint::libraries::CORE_TYPES;
use crate::lint::names::is_upper_camel_case;
use crate::lint::scope::{self, Declaration};
use crate::lint::{Finding, Linter};
use crate::token::{TokenId, TokenKind};

pub(super) fn is_below_if_null(node: &Node) -> bool {
    matches!(
        node,
        Node::AssignmentExpression(_)
            | Node::CascadeExpression(_)
            | Node::ConditionalExpression(_)
            | Node::PatternAssignment(_)
            | Node::ThrowExpression(_)
    )
}

impl Linter<'_> {
    fn cascade_operator(&self, mut section: NodeId) -> Option<TokenId> {
        let ast = self.ast;
        loop {
            section = match ast.node(section) {
                Node::AssignmentExpression(assignment) => assignment.left_hand_side,
                Node::IndexExpression(index) => match index.period {
                    Some(period) => return Some(period),
                    None => index.target?,
                },
                Node::MethodInvocation(call) => return call.operator,
                Node::PropertyAccess(access) => return Some(access.operator),
                _ => return None,
            };
        }
    }

    fn can_be_skipped(&self, mut node: NodeId) -> bool {
        let ast = self.ast;
        loop {
            let (target, operator) = match ast.node(node) {
                Node::PropertyAccess(access) => (access.target, Some(access.operator)),
                Node::MethodInvocation(call) => (call.target, call.operator),
                Node::IndexExpression(index) => (index.target, index.question),
                Node::PostfixExpression(postfix) => (Some(postfix.operand), None),
                Node::FunctionExpressionInvocation(call) => (Some(call.function), None),
                _ => return false,
            };
            if operator.is_some_and(|operator| {
                matches!(
                    ast.kind(operator),
                    TokenKind::Question | TokenKind::QuestionPeriod
                )
            }) {
                return true;
            }
            let Some(target) = target else {
                return false;
            };
            node = target;
        }
    }

    pub(super) fn is_type(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let is_upper = |name: NodeId| is_upper_camel_case(ast.text(name));
        match ast.node(node) {
            Node::SimpleIdentifier(_) => {}
            Node::PrefixedIdentifier(access) => {
                let prefix = self.resolve(node, ast.text(access.prefix));
                return prefix == Some(Declaration::Prefix) || is_upper(access.identifier);
            }
            Node::PropertyAccess(access) => return is_upper(access.property_name),
            _ => return false,
        }
        let name = ast.text(node);
        match self.resolve(node, name) {
            Some(Declaration::TypeParameter(_)) => true,
            Some(Declaration::TopLevel(found, _)) => !matches!(
                ast.node(found),
                Node::VariableDeclaration(_) | Node::FunctionDeclaration(_)
            ),
            Some(_) => false,
            None => CORE_TYPES.contains_key(name) || is_upper_camel_case(name),
        }
    }

    pub(super) fn single_cascade(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_cascade = |node: &Node| matches!(node, Node::CascadeExpression(_));
        let node = owners.exact(ast, finding, is_cascade)?;
        let Node::CascadeExpression(cascade) = ast.node(node) else {
            return None;
        };
        let is_tight = matches!(ast.node(cascade.target), Node::PostfixExpression(postfix)
            if ast.kind(postfix.operator) == TokenKind::Bang)
            || matches!(
                ast.node(cascade.target),
                Node::SimpleIdentifier(_)
                    | Node::PrefixedIdentifier(_)
                    | Node::PropertyAccess(_)
                    | Node::MethodInvocation(_)
                    | Node::FunctionExpressionInvocation(_)
                    | Node::InstanceCreationExpression(_)
                    | Node::IndexExpression(_)
                    | Node::ParenthesizedExpression(_)
                    | Node::ThisExpression(_)
                    | Node::SuperExpression(_)
                    | Node::SimpleStringLiteral(_)
                    | Node::ListLiteral(_)
            );
        let &[section] = ast.list(cascade.cascade_sections) else {
            return None;
        };
        let operator = self.cascade_operator(section)?;
        let is_index = ast.kind(ast.next(operator)) == TokenKind::OpenBracket;
        let new = match (ast.kind(operator), is_index) {
            (TokenKind::PeriodPeriod, false) => ".",
            (TokenKind::PeriodPeriod, true) => "",
            (TokenKind::QuestionPeriodPeriod, false) => "?.",
            (TokenKind::QuestionPeriodPeriod, true) => "?",
            _ => return None,
        };
        let is_skipped = ast.kind(operator) == TokenKind::PeriodPeriod
            && (self.can_be_skipped(cascade.target) || self.is_type(cascade.target));
        let edit = Edit::replace(self.token_start(operator), self.stop(operator), new);
        (is_tight && !is_skipped).then(|| vec![edit])
    }

    pub(super) fn mentions(&self, root: NodeId, name: &str) -> bool {
        let mut is_found = false;
        scope::walk(self.ast, root, &mut |node| {
            is_found |= matches!(self.ast.node(node), Node::SimpleIdentifier(_))
                && self.ast.text(node) == name;
        });
        is_found
    }

    fn is_empty_list(&self, node: NodeId) -> bool {
        matches!(self.ast.node(node), Node::ListLiteral(list) if list.elements.is_empty())
    }

    fn has_other_type(&self, target: &ListLiteral, added: &ListLiteral) -> bool {
        let text = |types: Option<NodeId>| types.map(|types| self.ast.text(types));
        added.type_arguments.is_some() && text(added.type_arguments) != text(target.type_arguments)
    }

    fn added_elements(
        &self,
        target: &ListLiteral,
        section: NodeId,
    ) -> Option<(&'static str, String)> {
        const ADDS: &str = "prefer_inlined_adds";
        const SPREADS: &str = "prefer_spread_collections";
        let ast = self.ast;
        let Node::MethodInvocation(call) = ast.node(section) else {
            return None;
        };
        let Node::ArgumentList(arguments) = ast.node(call.argument_list) else {
            return None;
        };
        let &[argument] = ast.list(arguments.arguments) else {
            return None;
        };
        let is_plain = call.target.is_none()
            && ast.kind(call.operator?) == TokenKind::PeriodPeriod
            && !matches!(ast.node(argument), Node::NamedArgument(_));
        let text = ast.text(argument);
        let found = match (ast.text(call.method_name), ast.node(argument)) {
            _ if !is_plain => return None,
            ("addAll", _) if self.is_unchecked(argument) => return None,
            ("add", _) => (ADDS, text.to_owned()),
            ("addAll", Node::ListLiteral(list)) if !self.has_other_type(target, list) => {
                let elements = ast.list(list.elements);
                let start = ast.offset(*elements.first()?);
                let end = ast.end_offset(*elements.last()?);
                (ADDS, ast.source[start as usize..end as usize].to_owned())
            }
            ("addAll", Node::BinaryExpression(binary))
                if ast.kind(binary.operator) == TokenKind::QuestionQuestion
                    && self.is_empty_list(binary.right_operand) =>
            {
                (SPREADS, format!("...?{}", ast.text(binary.left_operand)))
            }
            ("addAll", Node::ConditionalExpression(conditional))
                if self.is_empty_list(conditional.else_expression) =>
            {
                let condition = ast.text(conditional.condition);
                let then = ast.text(conditional.then_expression);
                (SPREADS, format!("if ({condition}) ...{then}"))
            }
            ("addAll", Node::ListLiteral(list)) if list.elements.is_empty() => return None,
            ("addAll", Node::ListLiteral(_)) => (ADDS, format!("...{text}")),
            ("addAll", _) => (SPREADS, format!("...{text}")),
            _ => return None,
        };
        Some(found)
    }

    pub(super) fn inlined_elements(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, name) = owners.owner(finding)?;
        let Node::CascadeExpression(cascade) = ast.node(ast.parent(ast.parent(name)?)?) else {
            return None;
        };
        let Node::ListLiteral(target) = ast.node(cascade.target) else {
            return None;
        };
        if target.type_arguments.is_none() || target.const_keyword.is_some() {
            return None;
        }
        let sections = ast.list(cascade.cascade_sections);
        let has_comments = sections
            .iter()
            .map(|&section| ast.begin(section))
            .chain([target.right_bracket])
            .any(|token| !ast.comments_before(token).is_empty());
        if has_comments {
            return None;
        }
        let ignored = Ignored::new(ast);
        let mut elements = Vec::new();
        let mut removed: Vec<Edit> = Vec::new();
        for &section in sections {
            let start = ast.offset(section);
            let Some((rule, added)) = self.added_elements(target, section) else {
                break;
            };
            let line = ast.line(start);
            let is_first = removed.is_empty();
            if !is_first && (ignored.contains(rule, line) || !self.is_enabled(rule)) {
                break;
            }
            let edit = Edit::delete(start, ast.end_offset(section));
            if !is_first && !self.is_harmless(owners, finding, std::slice::from_ref(&edit)) {
                break;
            }
            elements.push(added);
            removed.push(edit);
        }
        let from = self.token_start(target.left_bracket);
        if !self.can_move_text(owners, from, removed.last()?.end) {
            return None;
        }
        let elements = elements.join(", ");
        let last = ast.list(target.elements).last();
        let mut edits = vec![match last {
            Some(&last) => Edit::insert(ast.end_offset(last), format!(", {elements}")),
            None => Edit::insert(self.stop(target.left_bracket), elements),
        }];
        edits.append(&mut removed);
        Some(edits)
    }

    pub(super) fn is_not(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_prefix = |node: &Node| matches!(node, Node::PrefixExpression(_));
        let node = owners.exact(ast, finding, is_prefix)?;
        let Node::PrefixExpression(prefix) = ast.node(node) else {
            return None;
        };
        let Node::ParenthesizedExpression(group) = ast.node(prefix.operand) else {
            return None;
        };
        let Node::IsExpression(is) = ast.node(group.expression) else {
            return None;
        };
        let parent = ast.node(ast.parent(node)?);
        let is_loose = match parent {
            Node::BinaryExpression(binary) => matches!(
                ast.kind(binary.operator),
                TokenKind::QuestionQuestion
                    | TokenKind::BarBar
                    | TokenKind::AmpAmp
                    | TokenKind::EqEq
                    | TokenKind::BangEq
            ),
            Node::IndexExpression(parent) => parent.index == node,
            Node::ParenthesizedExpression(_) => true,
            _ => !parent.is_expression() || is_below_if_null(parent),
        };
        let mut edits = vec![Edit::insert(self.stop(is.is_operator), "!")];
        if is_loose {
            let (open, close) = (group.left_parenthesis, group.right_parenthesis);
            edits.push(Edit::delete(finding.start, self.stop(open)));
            edits.push(Edit::delete(self.token_start(close), finding.end));
        } else {
            edits.push(Edit::delete(finding.start, self.stop(prefix.operator)));
        }
        Some(edits)
    }

    pub(super) fn without_this(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, node) = owners.owner(finding)?;
        let end = match ast.node(node) {
            Node::ConstructorFieldInitializer(initializer) => ast.offset(initializer.field_name),
            Node::ThisExpression(_) => {
                let (operator, name) = match ast.node(ast.parent(node)?) {
                    Node::PropertyAccess(access) => (access.operator, access.property_name),
                    Node::MethodInvocation(call) => (call.operator?, call.method_name),
                    _ => return None,
                };
                let found = self.resolve(node, ast.text(name));
                if !matches!(found, None | Some(Declaration::Member(..))) {
                    return None;
                }
                let first = ast.next(operator);
                if self.becomes_generic([first, first], [ast.begin(node), operator]) {
                    return None;
                }
                self.stop(operator)
            }
            _ => return None,
        };
        Some(vec![Edit::delete(finding.start, end)])
    }
}
