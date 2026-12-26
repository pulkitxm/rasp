use super::Linter;
use super::scope::Declaration;
use super::text::parts;
use super::types::MOST_ALIASES;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const SINGLE: &str = "prefer_single_quotes";
const INNER: &str = "avoid_escaping_inner_quotes";
const SPACES: &str = "missing_whitespace_between_adjacent_strings";
const COMPOSED: &str = "prefer_interpolation_to_compose_strings";
const IN_LIST: &str = "no_adjacent_strings_in_list";
const REGEXP: &str = "RegExp";
const WHITESPACE: [char; 4] = [' ', '\n', '\r', '\t'];

fn is_double_quoted(lexeme: &str) -> bool {
    lexeme.strip_prefix('r').unwrap_or(lexeme).starts_with('"')
}

impl Linter<'_> {
    pub(super) fn quotes(&mut self) {
        let is_single = self.is_enabled(SINGLE);
        if !is_single && !self.is_enabled(INNER) {
            return;
        }
        let ast = self.ast;
        let mut stack = vec![(ast.root, false)];
        while let Some((node, is_nested)) = stack.pop() {
            let is_interpolation = matches!(ast.node(node), Node::StringInterpolation(_));
            ast.for_each_child(node, &mut |child| {
                stack.push((child, is_nested || is_interpolation));
            });
            if !is_interpolation && !matches!(ast.node(node), Node::SimpleStringLiteral(_)) {
                continue;
            }
            let is_double = is_double_quoted(ast.lexeme(ast.begin(node)));
            if is_single && is_double && !is_nested && !self.needs_double_quotes(node) {
                self.report_node(SINGLE, node, "Unnecessary use of double quotes.");
            }
            self.inner_quotes(node, is_double);
        }
    }

    fn needs_double_quotes(&self, node: NodeId) -> bool {
        let ast = self.ast;
        if parts(ast, node).iter().any(|part| part.contains('\'')) {
            return true;
        }
        let mut stack = Vec::new();
        ast.for_each_child(node, &mut |child| stack.push(child));
        while let Some(node) = stack.pop() {
            if matches!(
                ast.node(node),
                Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
            ) {
                return true;
            }
            ast.for_each_child(node, &mut |child| stack.push(child));
        }
        false
    }

    fn inner_quotes(&mut self, node: NodeId, is_double: bool) {
        let ast = self.ast;
        let lexeme = ast.lexeme(ast.begin(node));
        if !self.is_enabled(INNER) || lexeme.starts_with('r') || ast.is_multiline_string(node) {
            return;
        }
        let (own, other) = if is_double { ('"', '\'') } else { ('\'', '"') };
        let parts = parts(ast, node);
        if parts.iter().any(|part| part.contains(own))
            && !parts.iter().any(|part| part.contains(other))
        {
            self.report_node(
                INNER,
                node,
                format!("Unnecessary use of escaped inner quotes, use {other} around the string."),
            );
        }
    }

    pub(super) fn is_regexp(&self, node: NodeId, name: &str) -> bool {
        let ast = self.ast;
        let mut name = name;
        for _ in 0..MOST_ALIASES {
            if name == REGEXP {
                return true;
            }
            let Some(Declaration::TopLevel(alias, _)) = self.resolve(node, name) else {
                return false;
            };
            let Node::GenericTypeAlias(alias) = ast.node(alias) else {
                return false;
            };
            let Node::NamedType(ty) = ast.node(alias.ty) else {
                return false;
            };
            name = ast.lexeme(ty.name);
        }
        false
    }

    fn is_pattern(&self, strings: NodeId) -> bool {
        let ast = self.ast;
        let list = ast.parent(strings);
        let Some(call) = list
            .filter(|&list| matches!(ast.node(list), Node::ArgumentList(_)))
            .and_then(|list| ast.parent(list))
        else {
            return false;
        };
        match ast.node(call) {
            Node::InstanceCreationExpression(creation) => {
                match ast.node(creation.constructor_name) {
                    Node::ConstructorName(name) => match ast.node(name.ty) {
                        Node::NamedType(ty) => self.is_regexp(call, ast.lexeme(ty.name)),
                        _ => false,
                    },
                    _ => false,
                }
            }
            Node::MethodInvocation(invocation) => {
                let name = ast.text(invocation.method_name);
                match invocation.target {
                    None if invocation.operator.is_some() => false,
                    None => name == "matches" || self.is_regexp(call, name),
                    Some(target) => {
                        matches!(ast.node(target), Node::SimpleIdentifier(_))
                            && self.resolve(call, ast.text(target)) == Some(Declaration::Prefix)
                            && name == REGEXP
                    }
                }
            }
            _ => false,
        }
    }

    pub(super) fn adjacent_strings(&mut self, node: NodeId, strings: &[NodeId]) {
        let ast = self.ast;
        if !self.is_enabled(SPACES) || self.is_pattern(node) {
            return;
        }
        let mut current = strings.first().map(|&string| parts(ast, string));
        for pair in strings.windows(2) {
            let next = parts(ast, pair[1]);
            let is_interpolated =
                |string: NodeId| matches!(ast.node(string), Node::StringInterpolation(_));
            let before = current.unwrap_or_default();
            let ends = before.last().is_some_and(|last| {
                last.ends_with(WHITESPACE) || (last.is_empty() && is_interpolated(pair[0]))
            });
            let starts = next.first().is_some_and(|first| {
                first.starts_with(WHITESPACE) || (first.is_empty() && is_interpolated(pair[1]))
            });
            if !ends && !starts && before.iter().any(|part| part.contains(WHITESPACE)) {
                self.report_node(
                    SPACES,
                    pair[0],
                    "Missing whitespace between adjacent strings.",
                );
            }
            current = Some(next);
        }
    }

    fn string_in_list(&mut self, element: NodeId) {
        if matches!(self.ast.node(element), Node::AdjacentStrings(_)) {
            self.report_node(
                IN_LIST,
                element,
                "Don't use adjacent strings in a list literal.",
            );
        }
    }

    pub(super) fn strings_in_list(&mut self, node: NodeId) {
        let ast = self.ast;
        if !self.is_enabled(IN_LIST) {
            return;
        }
        match ast.node(node) {
            Node::ListLiteral(literal) => {
                for &element in ast.list(literal.elements) {
                    self.string_in_list(element);
                }
            }
            Node::SetOrMapLiteral(literal) => {
                for &element in ast.list(literal.elements) {
                    self.string_in_list(element);
                }
            }
            Node::ForElement(element) => self.string_in_list(element.body),
            Node::IfElement(element) => {
                self.string_in_list(element.else_element.unwrap_or(element.then_element));
            }
            Node::SwitchPatternCase(case) => self.strings_in_pattern(case.guarded_pattern),
            _ => {}
        }
    }

    fn strings_in_pattern(&mut self, guarded: NodeId) {
        let ast = self.ast;
        let Node::GuardedPattern(guarded) = ast.node(guarded) else {
            return;
        };
        let mut pattern = guarded.pattern;
        while let Node::ParenthesizedPattern(inner) = ast.node(pattern) {
            pattern = inner.pattern;
        }
        let Node::ListPattern(list) = ast.node(pattern) else {
            return;
        };
        for &element in ast.list(list.elements) {
            if let Node::ConstantPattern(constant) = ast.node(element) {
                self.string_in_list(self.unparenthesized(constant.expression));
            }
        }
    }

    fn is_plus(&self, node: NodeId) -> Option<(NodeId, TokenId, NodeId)> {
        match self.ast.node(node) {
            Node::BinaryExpression(binary) if self.ast.kind(binary.operator) == TokenKind::Plus => {
                Some((binary.left_operand, binary.operator, binary.right_operand))
            }
            _ => None,
        }
    }

    pub(super) fn string_concatenation(&mut self, node: NodeId) {
        let ast = self.ast;
        if !self.is_enabled(COMPOSED)
            || self.is_plus(node).is_none()
            || ast.parent(node).is_some_and(|parent| {
                self.is_plus(parent)
                    .is_some_and(|(left, _, _)| left == node)
            })
        {
            return;
        }
        let mut operands = Vec::new();
        let mut left = node;
        while let Some((next, _, right)) = self.is_plus(left) {
            operands.push(right);
            left = next;
        }
        if !matches!(ast.node(left), Node::BinaryExpression(_)) {
            operands.push(left);
        }
        operands.reverse();
        let is_raw = |node: NodeId| {
            matches!(ast.node(node), Node::SimpleStringLiteral(_))
                && ast.lexeme(ast.begin(node)).starts_with('r')
        };
        let mut at = 0;
        while let Some(&[left, right]) = operands.get(at..at + 2) {
            at += 1;
            let is_literal = ast.is_string_literal(left);
            if is_literal == ast.is_string_literal(right)
                || is_raw(left)
                || is_raw(right)
                || self.is_to_string(left, true)
                || self.is_to_string(right, true)
            {
                continue;
            }
            match is_literal.then_some(true).or_else(|| self.is_string(left)) {
                Some(true) => {
                    self.report(
                        COMPOSED,
                        ast.offset(left),
                        ast.end_offset(right),
                        "Use interpolation to compose strings and values.",
                    );
                    at += 1;
                }
                Some(false) => {}
                None => {
                    self.mark_uncertain(COMPOSED, left);
                    return;
                }
            }
        }
    }

    pub(super) fn is_to_string(&self, node: NodeId, has_arguments: bool) -> bool {
        let ast = self.ast;
        matches!(ast.node(node), Node::MethodInvocation(call)
            if ast.text(call.method_name) == "toString"
                && ast.argument_list(call.argument_list).1.is_empty() != has_arguments)
    }
}
