use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use super::array::{brace_parts, in_braces};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, TestExpr, WordPart};
use crate::token::Token;
use crate::walk::Node;
use std::collections::HashSet;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Word(word) if matches_files(tree, id) => {
                let braces = brace_parts(word);
                for (at, (part_id, part)) in tree.children(id).zip(&word.parts).enumerate() {
                    let negated = matches!(part, WordPart::Glob(_)) && runs(tree, id);
                    if matches!(part, WordPart::Lit(_) | WordPart::Glob(_))
                        && !negated
                        && !in_braces(&braces, at)
                    {
                        repeated(lint, tree.span(part_id));
                    }
                }
            }
            Node::Assign(assign) if assign.naked => {
                if let Some(ArithmExpr::Word(_)) = assign.index {
                    repeated(lint, tree.span(id));
                }
            }
            _ => {}
        }
    }
}

fn runs(tree: &Tree<'_>, id: Id) -> bool {
    tree.parent(id).is_some_and(|parent| {
        matches!(tree.node(parent), Node::Command(_))
            && tree
                .words(parent)
                .next()
                .is_some_and(|(first, _)| first == id)
    })
}

fn matches_files(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Command(Command::Call(call)) => !call
            .args
            .first()
            .and_then(literal)
            .is_some_and(|name| matches!(name.as_str(), "tr" | "read")),
        Node::Command(_) | Node::CaseItem(_) | Node::Assign(_) | Node::Elem(_) => true,
        Node::List(name) => name == "in",
        Node::Redirect(redir) => !redir.is_hdoc(),
        Node::Test(_) => tree.parent(parent).is_none_or(|around| {
            !matches!(
                tree.node(around),
                Node::Test(TestExpr::Binary(test)) if test.op == Token::TsReMatch
            )
        }),
        _ => false,
    }
}

fn repeated(lint: &mut Lint<'_, '_>, (start, stop): (usize, usize)) {
    let text = lint.tree.text((start, stop));
    let mut open: Option<(usize, String)> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let Some((from, inside)) = &mut open else {
            if c == '\\' {
                _ = chars.next();
            } else if c == '[' {
                _ = chars.next_if(|(_, c)| matches!(c, '!' | '^'));
                let first = chars.next_if(|(_, c)| *c == ']');
                open = Some((at, first.map(|(_, c)| c).into_iter().collect()));
            }
            continue;
        };
        match c {
            '\\' => inside.extend(chars.next().map(|(_, c)| c).filter(|c| *c != '\n')),
            '$' | '"' | '\'' | '`' => return,
            ']' => {
                if doubled(inside) {
                    lint.span(
                        2102,
                        Severity::Info,
                        (start + *from, start + at + 1),
                        "`[...]` matches one character, and a character is listed twice here.",
                    );
                }
                open = None;
            }
            _ => inside.push(c),
        }
    }
}

fn doubled(inside: &str) -> bool {
    let named = inside.len() > 1 && inside.starts_with(':') && inside.ends_with(':');
    if named || inside.contains('[') {
        return false;
    }
    let mut seen = HashSet::new();
    inside.chars().any(|c| c != '-' && !seen.insert(c))
}
