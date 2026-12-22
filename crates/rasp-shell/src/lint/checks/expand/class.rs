use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use super::array::brace_parts;
use super::flat::in_class_name;
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, TestExpr, WordPart};
use crate::token::Token;
use crate::walk::Node;
use std::collections::HashSet;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Word(word)
                if tree.text(tree.span(id)).contains('[')
                    && matches_files(tree, id)
                    && !names_a_variable(tree, id) =>
            {
                let braces = brace_parts(word);
                for (at, (part_id, part)) in tree.children(id).zip(&word.parts).enumerate() {
                    let negated = matches!(part, WordPart::Glob(glob) if glob.op == Token::GlobExcl)
                        && runs(tree, id);
                    if matches!(part, WordPart::Lit(_) | WordPart::Glob(_))
                        && !negated
                        && !braces.hold(at)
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

fn names_a_variable(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    if let Node::Test(_) = tree.node(parent) {
        let test = tree.parent(parent).map(|test| tree.node(test));
        return matches!(test, Some(Node::Test(TestExpr::Unary(test))) if test.op == Token::TsVarSet);
    }
    let words: Vec<_> = tree.words(parent).collect();
    let at = words.iter().position(|(word, _)| *word == id);
    let before = at.and_then(|at| words.get(at.checked_sub(1)?));
    before.is_some_and(|(_, word)| literal(word).as_deref() == Some("-v"))
        && words
            .first()
            .is_some_and(|(_, word)| literal(word).as_deref() == Some("["))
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
    let mut at = 0;
    while let Some(found) = text.get(at..).and_then(|rest| rest.find(['[', '\\'])) {
        let from = at + found;
        let Some(rest) = text.get(from..) else {
            return;
        };
        if rest.starts_with('\\') {
            at = from + 1 + rest.chars().nth(1).map_or(0, char::len_utf8);
            continue;
        }
        let class = class(rest);
        at = from + class.stop.max(1);
        if class.closed && doubled(&class.inside) {
            lint.span(
                2102,
                Severity::Info,
                (start + from, start + at),
                "`[...]` matches one character, and a character is listed twice here.",
            );
        }
    }
}

struct Class {
    inside: String,
    stop: usize,
    closed: bool,
}

fn class(text: &str) -> Class {
    let mut class = Class {
        inside: String::new(),
        stop: 0,
        closed: false,
    };
    let mut chars = text.char_indices().skip(1).peekable();
    _ = chars.next_if(|(_, c)| matches!(c, '!' | '^'));
    while let Some((at, c)) = chars.next() {
        class.stop = at;
        let next = chars.peek().map(|(_, c)| *c);
        match c {
            ']' if !class.inside.is_empty() => {
                class.stop = at + 1;
                class.closed = true;
                return class;
            }
            '[' if next == Some(':') => {
                class.inside.push(c);
                _ = chars.next();
                while let Some((_, c)) = chars.next_if(|(_, c)| in_class_name(*c)) {
                    class.inside.push(c);
                }
                let ends = chars.next().is_some_and(|(_, c)| c == ':')
                    && chars.next().is_some_and(|(_, c)| c == ']');
                if !ends {
                    return class;
                }
            }
            '\\' => class
                .inside
                .extend(chars.next().map(|(_, c)| c).filter(|c| *c != '\n')),
            '{' | '}' | '$' | '"' | '\'' | '`' | '“' | '”' | '‘' | '’' => {
                class.stop = at + c.len_utf8();
                return class;
            }
            _ => class.inside.push(c),
        }
    }
    class.stop = text.len();
    class
}

fn doubled(inside: &str) -> bool {
    let named = inside.len() > 1 && inside.starts_with(':') && inside.ends_with(':');
    if named || inside.contains('[') {
        return false;
    }
    let mut seen = HashSet::new();
    inside.chars().any(|c| c != '-' && !seen.insert(c))
}
