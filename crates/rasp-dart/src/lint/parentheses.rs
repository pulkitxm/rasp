use super::Linter;
use super::creations::is_type_like;
use super::libraries::CORE_TYPES;
use super::scope::Declaration;
use super::types::Type;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const RULE: &str = "unnecessary_parenthesis";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Needed,
    Unnecessary,
    Unknown,
}

use Verdict::{Needed, Unknown, Unnecessary};

const fn is_statement(node: &Node) -> bool {
    matches!(
        node,
        Node::Block(_)
            | Node::AssertStatement(_)
            | Node::BreakStatement(_)
            | Node::ContinueStatement(_)
            | Node::DoStatement(_)
            | Node::EmptyStatement(_)
            | Node::ExpressionStatement(_)
            | Node::ForStatement(_)
            | Node::FunctionDeclarationStatement(_)
            | Node::IfStatement(_)
            | Node::LabeledStatement(_)
            | Node::PatternVariableDeclarationStatement(_)
            | Node::ReturnStatement(_)
            | Node::SwitchStatement(_)
            | Node::TryStatement(_)
            | Node::VariableDeclarationStatement(_)
            | Node::WhileStatement(_)
            | Node::YieldStatement(_)
    )
}

impl Linter<'_> {
    pub(super) fn parenthesis(&mut self, node: NodeId, expression: NodeId) {
        if !self.is_enabled(RULE) {
            return;
        }
        let Some(parent) = self.ast.parent(node) else {
            return;
        };
        let verdict = match self.verdict(node, parent, expression) {
            Unnecessary => match self.can_mean_a_record(parent, expression) {
                Some(true) => Needed,
                Some(false) => Unnecessary,
                None => Unknown,
            },
            verdict => verdict,
        };
        match verdict {
            Needed => {}
            Unnecessary => self.report_node(RULE, node, "Unnecessary use of parentheses."),
            Unknown => self.mark_uncertain(RULE, node),
        }
    }

    fn can_mean_a_record(&self, parent: NodeId, expression: NodeId) -> Option<bool> {
        let ast = self.ast;
        if matches!(ast.node(expression), Node::RecordLiteral(_)) {
            return Some(false);
        }
        let ty = match ast.node(parent) {
            Node::ArgumentList(_) | Node::NamedArgument(_) => None,
            Node::VariableDeclaration(_) => match ast.parent(parent).map(|list| ast.node(list)) {
                Some(Node::VariableDeclarationList(list)) => list.ty,
                _ => None,
            },
            _ => return Some(false),
        };
        let is_record = ty.and_then(|ty| {
            self.is_kind(Type::Written(ty), |ty, _| {
                matches!(ast.node(ty), Node::RecordTypeAnnotation(_))
            })
        });
        is_record.or_else(|| self.is_never_a_record(expression).then_some(false))
    }

    fn is_never_a_record(&self, node: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(node) {
            Node::BooleanLiteral(_)
            | Node::ConstructorReference(_)
            | Node::DoubleLiteral(_)
            | Node::FunctionExpression(_)
            | Node::InstanceCreationExpression(_)
            | Node::IntegerLiteral(_)
            | Node::IsExpression(_)
            | Node::ListLiteral(_)
            | Node::NullLiteral(_)
            | Node::SetOrMapLiteral(_)
            | Node::SymbolLiteral(_)
            | Node::ThisExpression(_)
            | Node::TypeLiteral(_) => true,
            Node::SimpleIdentifier(_) if self.names_a_type(node) == Some(true) => true,
            Node::ParenthesizedExpression(inner) => self.is_never_a_record(inner.expression),
            Node::PrefixExpression(prefix) => ast.kind(prefix.operator) == TokenKind::Bang,
            Node::BinaryExpression(binary) => match ast.kind(binary.operator) {
                TokenKind::AmpAmp | TokenKind::BangEq | TokenKind::BarBar | TokenKind::EqEq => true,
                TokenKind::QuestionQuestion => {
                    self.is_never_a_record(binary.left_operand)
                        && self.is_never_a_record(binary.right_operand)
                }
                _ => self.is_plain_value(binary.left_operand),
            },
            Node::AsExpression(cast) => {
                self.is_kind(Type::Written(cast.ty), |ty, _| {
                    matches!(ast.node(ty), Node::RecordTypeAnnotation(_))
                }) == Some(false)
            }
            _ => self.is_plain_value(node),
        }
    }

    fn is_plain_value(&self, node: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(node) {
            Node::DoubleLiteral(_) | Node::IntegerLiteral(_) => true,
            Node::ParenthesizedExpression(inner) => self.is_plain_value(inner.expression),
            Node::BinaryExpression(binary) => self.is_plain_value(binary.left_operand),
            Node::PrefixExpression(prefix) => self.is_plain_value(prefix.operand),
            Node::PostfixExpression(postfix) => self.is_plain_value(postfix.operand),
            _ => self.is_core_value(node),
        }
    }

    fn verdict(&self, node: NodeId, parent: NodeId, expression: NodeId) -> Verdict {
        let ast = self.ast;
        let is_direct = match ast.node(parent) {
            Node::ConstantPattern(_) | Node::SpreadElement(_) => return Needed,
            Node::ParenthesizedExpression(_)
            | Node::InterpolationExpression(_)
            | Node::DoStatement(_)
            | Node::SwitchStatement(_)
            | Node::SwitchExpression(_)
            | Node::WhileStatement(_) => true,
            Node::ArgumentList(list) => list.arguments.len() == 1,
            Node::IfStatement(parent) => parent.expression == node,
            Node::IfElement(parent) => parent.expression == node,
            _ => false,
        };
        if is_direct {
            return Unnecessary;
        }
        let names_a_type = self.names_a_type(expression);
        if names_a_type == Some(true) {
            return Needed;
        }
        match self.beside_others(node, parent, expression) {
            Unnecessary if names_a_type.is_none() => Unknown,
            verdict => verdict,
        }
    }

    fn names_a_type(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let name = match ast.node(node) {
            Node::SimpleIdentifier(_) => ast.text(node),
            Node::PrefixedIdentifier(access) => {
                let prefix = ast.text(access.prefix);
                if self.resolve(node, prefix) != Some(Declaration::Prefix) {
                    return Some(false);
                }
                let name = ast.text(access.identifier);
                let is_core = self.is_core_through(prefix, name) && CORE_TYPES.contains_key(name);
                return (is_core || !is_type_like(name)).then_some(is_core);
            }
            _ => return Some(false),
        };
        match self.resolve(node, name) {
            Some(Declaration::TypeParameter(_)) => Some(true),
            Some(Declaration::TopLevel(declaration, _)) => Some(
                self.type_name_of(declaration).is_some()
                    || matches!(
                        ast.node(declaration),
                        Node::GenericTypeAlias(_) | Node::FunctionTypeAlias(_)
                    ),
            ),
            Some(_) => Some(false),
            None => {
                let is_core = matches!(name, "dynamic" | "Never") || self.core_type(name).is_some();
                (is_core || !is_type_like(name)).then_some(is_core)
            }
        }
    }

    fn beside_others(&self, node: NodeId, parent: NodeId, expression: NodeId) -> Verdict {
        let ast = self.ast;
        match ast.node(expression) {
            Node::ConditionalExpression(_) | Node::TypeLiteral(_) => return Needed,
            Node::ConstructorReference(_) => {
                let has_types = matches!(ast.node(parent), Node::FunctionExpressionInvocation(call)
                    if call.type_arguments.is_some());
                if !has_types {
                    return Unnecessary;
                }
            }
            Node::FunctionReference(reference) => {
                let verdict = self.larger_expression(node, parent, expression);
                return if verdict == Needed || self.is_function(reference.function) {
                    verdict
                } else {
                    Unknown
                };
            }
            _ => {}
        }
        if self.is_one_token(expression) || self.is_null_aware_chain(expression) {
            return self.short_expression(node, parent, expression);
        }
        let verdict = self.larger_expression(node, parent, expression);
        let as_constructor = match ast.node(parent) {
            Node::FunctionExpressionInvocation(call) if call.type_arguments.is_some() => Needed,
            _ => Unnecessary,
        };
        if verdict == as_constructor {
            return verdict;
        }
        match self.may_be_constructor(expression) {
            Some(true) => as_constructor,
            Some(false) => verdict,
            None => Unknown,
        }
    }

    fn is_function(&self, node: NodeId) -> bool {
        let ast = self.ast;
        match self.resolve(node, ast.text(node)) {
            Some(Declaration::TopLevel(found, _)) => {
                matches!(ast.node(found), Node::FunctionDeclaration(_))
            }
            Some(
                Declaration::Local(_)
                | Declaration::Function(_)
                | Declaration::Parameter(_)
                | Declaration::Member(..),
            ) => true,
            _ => false,
        }
    }

    fn may_be_constructor(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let class = match ast.node(node) {
            Node::PrefixedIdentifier(identifier) => Some(identifier.prefix),
            Node::PropertyAccess(access) => access.target,
            _ => None,
        };
        let Some(class) = class else {
            return Some(false);
        };
        let name = match ast.node(class) {
            Node::FunctionReference(_) => return Some(true),
            Node::PrefixedIdentifier(identifier) => identifier.prefix,
            _ => class,
        };
        if !matches!(ast.node(name), Node::SimpleIdentifier(_)) {
            return Some(false);
        }
        match self.resolve(node, ast.text(name)) {
            None => None,
            Some(Declaration::TopLevel(found, _)) => match ast.node(found) {
                Node::VariableDeclaration(_) | Node::FunctionDeclaration(_) => Some(false),
                _ => None,
            },
            Some(Declaration::Prefix) if name != class => None,
            Some(_) => Some(false),
        }
    }

    fn is_one_token(&self, node: NodeId) -> bool {
        self.ast.is_string_literal(node)
            || matches!(
                self.ast.node(node),
                Node::SimpleIdentifier(_)
                    | Node::IntegerLiteral(_)
                    | Node::DoubleLiteral(_)
                    | Node::NullLiteral(_)
                    | Node::BooleanLiteral(_)
            )
    }

    fn is_null_aware(&self, operator: TokenId) -> bool {
        matches!(
            self.ast.kind(operator),
            TokenKind::QuestionPeriod | TokenKind::QuestionPeriodPeriod
        )
    }

    fn is_null_aware_chain(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut next = Some(node);
        while let Some(node) = next {
            let (is_null_aware, target) = match ast.node(node) {
                Node::PropertyAccess(access) => {
                    (self.is_null_aware(access.operator), access.target)
                }
                Node::MethodInvocation(call) => (
                    call.operator
                        .is_some_and(|operator| self.is_null_aware(operator)),
                    call.target,
                ),
                Node::IndexExpression(index) => (
                    index.question.is_some()
                        || index
                            .period
                            .is_some_and(|period| self.is_null_aware(period)),
                    index.target,
                ),
                _ => return false,
            };
            if is_null_aware {
                return true;
            }
            next = target;
        }
        false
    }

    fn short_expression(&self, node: NodeId, parent: NodeId, expression: NodeId) -> Verdict {
        let ast = self.ast;
        let is_nullable_index = matches!(ast.node(expression), Node::IndexExpression(index)
            if index.question.is_some());
        match ast.node(parent) {
            Node::PropertyAccess(access) => match ast.text(access.property_name) {
                "hashCode" | "runtimeType" => Needed,
                _ => Unknown,
            },
            Node::MethodInvocation(call) => match ast.text(call.method_name) {
                "noSuchMethod" | "toString" => Needed,
                _ => Unknown,
            },
            Node::PostfixExpression(postfix) if ast.kind(postfix.operator) == TokenKind::Bang => {
                Needed
            }
            Node::ConditionalExpression(conditional)
                if is_nullable_index && conditional.then_expression == node =>
            {
                Needed
            }
            Node::MapLiteralEntry(entry) if is_nullable_index && entry.key == node => Needed,
            _ => Unnecessary,
        }
    }

    fn is_in_cascade(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            if matches!(ast.node(ancestor), Node::CascadeExpression(_)) {
                return true;
            }
            if is_statement(ast.node(ancestor)) {
                return false;
            }
            next = ast.parent(ancestor);
        }
        false
    }

    fn has_function(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if matches!(ast.node(node), Node::FunctionExpression(_)) {
                return true;
            }
            ast.for_each_child(node, &mut |child| stack.push(child));
        }
        false
    }

    fn is_bare_in_initializer(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let mut next = ast.parent(node);
        let mut is_known = true;
        while let Some(ancestor) = next {
            match ast.node(ancestor) {
                Node::ConstructorFieldInitializer(_) => return is_known.then_some(true),
                Node::BlockFunctionBody(_)
                | Node::ExpressionFunctionBody(_)
                | Node::EmptyFunctionBody(_)
                | Node::NativeFunctionBody(_) => return Some(false),
                Node::MethodInvocation(call) => {
                    if call.target.is_none() && self.is_function(call.method_name) {
                        return Some(false);
                    }
                    is_known = false;
                }
                _ => {}
            }
            next = ast.parent(ancestor);
        }
        Some(false)
    }

    fn has_whitespace(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut next = Some(node);
        while let Some(node) = next {
            next = match ast.node(node) {
                Node::AsExpression(_)
                | Node::AssignmentExpression(_)
                | Node::AwaitExpression(_)
                | Node::BinaryExpression(_)
                | Node::FunctionExpression(_)
                | Node::IsExpression(_)
                | Node::SwitchExpression(_) => return true,
                Node::InstanceCreationExpression(creation) => return creation.keyword.is_some(),
                Node::ListLiteral(literal) => return literal.const_keyword.is_some(),
                Node::SetOrMapLiteral(literal) => return literal.const_keyword.is_some(),
                Node::MethodInvocation(call) => call.target,
                Node::PropertyAccess(access) => access.target,
                _ => return false,
            };
        }
        false
    }

    fn starts_a_block(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            if matches!(ast.node(ancestor), Node::ExpressionStatement(_)) {
                return ast.begin(ancestor) == ast.begin(node);
            }
            next = ast.parent(ancestor);
        }
        false
    }

    fn larger_expression(&self, node: NodeId, parent: NodeId, expression: NodeId) -> Verdict {
        let ast = self.ast;
        let inner = ast.node(expression);
        let outer = ast.node(parent);
        if matches!(inner, Node::CascadeExpression(_)) || self.is_in_cascade(node) {
            return Needed;
        }
        let is_bare = self.has_function(node) && self.is_bare_in_initializer(node) != Some(false);
        let is_comparison = matches!(inner, Node::BinaryExpression(binary)
            if matches!(ast.kind(binary.operator), TokenKind::EqEq | TokenKind::BangEq));
        let is_whole_value = matches!(
            outer,
            Node::AssignmentExpression(_)
                | Node::ConstructorFieldInitializer(_)
                | Node::ReturnStatement(_)
                | Node::VariableDeclaration(_)
                | Node::YieldStatement(_)
        );
        let is_switch = matches!(outer, Node::ExpressionStatement(_))
            && matches!(inner, Node::SwitchExpression(_));
        if is_comparison && is_whole_value || is_switch {
            return Needed;
        }
        let is_argument = match outer {
            Node::ArgumentList(_) => true,
            Node::NamedArgument(_) => ast
                .parent(parent)
                .is_some_and(|list| matches!(ast.node(list), Node::ArgumentList(_))),
            _ => false,
        };
        let can_hold_spaces = is_whole_value
            || is_argument
            || matches!(
                outer,
                Node::ExpressionFunctionBody(_) | Node::RecordLiteral(_)
            );
        if !can_hold_spaces && self.has_whitespace(expression) {
            return Needed;
        }
        let is_needed = match outer {
            Node::BinaryExpression(_)
            | Node::ConditionalExpression(_)
            | Node::AsExpression(_)
            | Node::IsExpression(_) => true,
            Node::FunctionExpressionInvocation(_) => !matches!(inner, Node::PrefixedIdentifier(_)),
            Node::MethodInvocation(_) | Node::PropertyAccess(_)
                if matches!(
                    inner,
                    Node::PostfixExpression(_) | Node::PrefixExpression(_)
                ) =>
            {
                true
            }
            _ => {
                outer.is_expression()
                    && matches!(inner, Node::SetOrMapLiteral(_))
                    && self.starts_a_block(node)
            }
        };
        if is_needed {
            Needed
        } else if is_bare {
            match self.is_bare_in_initializer(node) {
                Some(true) => Needed,
                _ => Unknown,
            }
        } else {
            Unnecessary
        }
    }
}
