use super::{Edits, Owners};
use crate::ast::{Node, NodeId};
use crate::ext::string_contents;
use crate::lint::fix::{Edit, is_word};
use crate::lint::ignore::Ignored;
use crate::lint::strings::after_blank_first_line;
use crate::lint::text::is_multiline;
use crate::lint::{Finding, Linter};
use crate::scanner::position;
use crate::token::TokenKind;

fn is_quote(c: char) -> bool {
    matches!(c, '\'' | '"')
}

impl Linter<'_> {
    fn string(&self, owners: &Owners<'_>, finding: &Finding) -> Option<NodeId> {
        owners.exact(self.ast, finding, |node| {
            matches!(
                node,
                Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
            )
        })
    }

    fn touches_a_string(&self, start: u32, end: u32) -> bool {
        let source = self.ast.source.as_str();
        source[..start as usize].ends_with(is_quote) || source[end as usize..].starts_with(is_quote)
    }

    pub(super) fn other_quotes(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = self.string(owners, finding)?;
        let first = ast.lexeme(ast.begin(node));
        let is_raw = first.starts_with('r');
        let quote = first.trim_start_matches('r').chars().next()?;
        let other = if quote == '"' { "'" } else { "\"" };
        let length = if is_multiline(first) { 3 } else { 1 };
        if self.touches_a_string(finding.start, finding.end) {
            return None;
        }
        let start = finding.start + u32::from(is_raw);
        let quotes = other.repeat(length);
        let length = position(length);
        let mut edits = vec![
            Edit::replace(start, start + length, quotes.as_str()),
            Edit::replace(finding.end - length, finding.end, quotes),
        ];
        let texts = match ast.node(node) {
            Node::StringInterpolation(string) => ast.list(string.elements),
            _ => std::slice::from_ref(&node),
        };
        for &text in texts {
            if is_raw || matches!(ast.node(text), Node::InterpolationExpression(_)) {
                continue;
            }
            let from = ast.offset(text);
            let mut chars = ast.text(text).char_indices();
            while let Some((at, c)) = chars.next() {
                if c == '\\' && chars.next().is_some_and(|(_, c)| c == quote) {
                    let at = from + position(at);
                    edits.push(Edit::delete(at, at + 1));
                }
            }
        }
        edits.sort_by_key(|edit| edit.start);
        Some(edits)
    }

    pub(super) fn first_line(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = self.string(owners, finding)?;
        let Node::SimpleStringLiteral(string) = ast.node(node) else {
            return None;
        };
        let lexeme = ast.lexeme(string.literal);
        let quotes = if lexeme.starts_with('r') { 4 } else { 3 };
        let starts = after_blank_first_line(string_contents(lexeme)) == 0;
        starts.then(|| vec![Edit::insert(finding.start + quotes, self.eol())])
    }

    pub(super) fn without_raw(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        _ = self.string(owners, finding)?;
        let is_apart = !self.touches_a_string(finding.start, finding.end);
        is_apart.then(|| vec![Edit::delete(finding.start, finding.start + 1)])
    }

    pub(super) fn raw(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = self.string(owners, finding)?;
        let Node::SimpleStringLiteral(string) = ast.node(node) else {
            return None;
        };
        let lexeme = ast.lexeme(string.literal);
        let is_unclear =
            is_multiline(lexeme) && string_contents(lexeme).starts_with(['\\', ' ', '\t']);
        let before = &ast.source[..finding.start as usize];
        if is_unclear || before.ends_with(is_word) {
            return None;
        }
        let mut edits = vec![Edit::insert(finding.start, "r")];
        let mut chars = lexeme.char_indices();
        while let Some((at, c)) = chars.next() {
            if c == '\\' {
                let at = finding.start + position(at);
                edits.push(Edit::delete(at, at + 1));
                _ = chars.next();
            }
        }
        Some(edits)
    }

    fn without_plus(&self, node: NodeId) -> Option<Edit> {
        let ast = self.ast;
        let Node::BinaryExpression(binary) = ast.node(node) else {
            return None;
        };
        let is_joined = ast.kind(binary.operator) == TokenKind::Plus
            && ast.is_string_literal(binary.right_operand);
        let start = self.token_start(binary.operator);
        let next = ast.offset(binary.right_operand);
        let left = ast.lexeme(ast.end(binary.left_operand));
        let touches = ast.end_offset(binary.left_operand) == start;
        let is_open = is_multiline(left) || string_contents(left).is_empty();
        let gap = if touches && is_open { " " } else { "" };
        is_joined.then(|| Edit::replace(start, next, gap))
    }

    pub(super) fn adjacent_strings_fix(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, mut node) = owners.owner(finding)?;
        let mut edits = vec![self.without_plus(node)?];
        let mut ignored = None;
        while let Some(parent) = ast.parent(node)
            && let Node::BinaryExpression(binary) = ast.node(parent)
            && binary.left_operand == node
            && let Some(edit) = self.without_plus(parent)
        {
            let ignored = ignored.get_or_insert_with(|| Ignored::new(ast));
            if ignored.contains(finding.rule, ast.line(edit.start))
                || !self.is_harmless(owners, finding, std::slice::from_ref(&edit))
            {
                break;
            }
            edits.push(edit);
            node = parent;
        }
        Some(edits)
    }

    pub(super) fn without_braces(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let (_, node) = owners.owner(finding)?;
        let Node::InterpolationExpression(part) = self.ast.node(node) else {
            return None;
        };
        let start = self.ast.offset(part.expression);
        let bracket = self.token_start(part.right_bracket?);
        let is_only_a_name = start == self.stop(part.left_bracket)
            && bracket == self.ast.end_offset(part.expression);
        is_only_a_name.then(|| {
            vec![
                Edit::replace(finding.start, start, "$"),
                Edit::delete(bracket, finding.end),
            ]
        })
    }

    pub(super) fn without_escape(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, node) = owners.containing(finding.start)?;
        let start = finding.start;
        let plain = Some(vec![Edit::delete(start, start + 1)]);
        let Node::InterpolationString(_) = ast.node(node) else {
            return plain;
        };
        let Node::StringInterpolation(string) = ast.node(ast.parent(node)?) else {
            return None;
        };
        let elements = ast.list(string.elements);
        let index = elements.iter().position(|&element| element == node)?;
        let before = index.checked_sub(1).map(|before| elements[before]);
        let Some(before) = before.filter(|_| ast.offset(node) == start) else {
            return plain;
        };
        match ast.node(before) {
            Node::InterpolationExpression(part) if part.right_bracket.is_none() => Some(vec![
                Edit::insert(ast.offset(before) + 1, "{"),
                Edit::replace(start, start + 1, "}"),
            ]),
            _ => plain,
        }
    }
}
