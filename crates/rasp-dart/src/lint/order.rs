use super::rules::directives;
use super::{Linter, comments};
use crate::ast::{Node, NodeId, NodeList};
use crate::options::Version;
use crate::token::TokenId;

const PATTERNS: Version = Version::new(3, 0);

fn is_library_name(name: &str) -> bool {
    let is_part = |c: u8| c == b'_' || c.is_ascii_lowercase() || c.is_ascii_digit();
    name.split('.').enumerate().all(|(index, part)| {
        part.bytes().all(is_part)
            && (index == 0 || part.starts_with(|c: char| c.is_ascii_lowercase()))
    })
}

impl Linter<'_> {
    pub(super) fn single_nodes(&mut self, node: NodeId) {
        let ast = self.ast;
        match ast.node(node) {
            Node::VariableDeclarationList(list) => {
                let is_loop = ast.parent(node).is_some_and(|parent| {
                    matches!(ast.node(parent), Node::ForPartsWithDeclarations(_))
                });
                if let Some(&second) = ast.list(list.variables).get(1)
                    && !is_loop
                {
                    self.report_token(
                        "avoid_multiple_declarations_per_line",
                        ast.begin(second),
                        "Multiple variables declared on a single line.",
                    );
                }
            }
            Node::ShowCombinator(combinator) => self.combinator(node, combinator.names),
            Node::HideCombinator(combinator) => self.combinator(node, combinator.names),
            Node::ThrowExpression(_) => self.throw_in_finally(node),
            Node::BreakStatement(statement) if statement.label.is_none() => {
                self.last_break(node);
            }
            Node::LibraryDirective(library) => self.library(node, library.name),
            _ => {}
        }
    }

    fn combinator(&mut self, node: NodeId, names: NodeList) {
        let ast = self.ast;
        let names = ast.list(names);
        if !names.is_sorted_by_key(|&name| ast.text(name)) {
            self.report_node(
                "combinators_ordering",
                node,
                "Sort combinator names alphabetically.",
            );
        }
    }

    fn throw_in_finally(&mut self, node: NodeId) {
        const RULE: &str = "throw_in_finally";
        let ast = self.ast;
        if !self.is_enabled(RULE) {
            return;
        }
        let mut child = node;
        while let Some(parent) = ast.parent(child) {
            match ast.node(parent) {
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => return,
                Node::TryStatement(statement) => {
                    if statement.finally_block == Some(child) {
                        self.report_node(RULE, node, "Use of 'throw' in 'finally' block.");
                    }
                    return;
                }
                _ => child = parent,
            }
        }
    }

    fn last_break(&mut self, node: NodeId) {
        let ast = self.ast;
        let statements = match ast.parent(node).map(|parent| ast.node(parent)) {
            Some(Node::SwitchCase(member)) => member.statements,
            Some(Node::SwitchPatternCase(member)) => member.statements,
            Some(Node::SwitchDefault(member)) => member.statements,
            _ => return,
        };
        let statements = ast.list(statements);
        if self.language_version >= PATTERNS
            && statements.len() > 1
            && statements.last() == Some(&node)
        {
            self.report_node("unnecessary_breaks", node, "Unnecessary 'break' statement.");
        }
    }

    fn library(&mut self, node: NodeId, name: Option<NodeId>) {
        let ast = self.ast;
        if let Some(name) = name {
            let mut text = String::new();
            let mut token: TokenId = ast.begin(name);
            loop {
                text.push_str(ast.lexeme(token));
                if token == ast.end(name) {
                    break;
                }
                token = ast.next(token);
            }
            if !is_library_name(&text) {
                let message = format!(
                    "The library name '{text}' isn't a lower_case_with_underscores identifier."
                );
                self.report_node("library_names", name, message);
            }
        }
        let has_parts =
            directives(ast).any(|directive| matches!(ast.node(directive), Node::PartDirective(_)));
        if !has_parts && ast.metadata(node).is_empty() && comments::of(ast, node).is_none() {
            self.report_node(
                "unnecessary_library_directive",
                node,
                "Library directives without comments or annotations should be avoided.",
            );
        }
    }
}
