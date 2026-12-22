use std::collections::HashSet;

use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, literal};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, WordPart};
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let keyed = keyed(tree);
    for id in 0..tree.len() {
        entry(lint, id, &keyed);
    }
}

fn entry(lint: &mut Lint<'_, '_>, id: Id, keyed: &HashSet<&str>) {
    let tree = lint.tree;
    match tree.node(id) {
        Node::Assign(assign) => {
            if let Some(ArithmExpr::Word(word)) = &assign.index
                && let [part @ WordPart::Arithm(sum)] = word.parts.as_slice()
                && !sum.bracket
                && !assign_name(assign).is_some_and(|name| keyed.contains(name))
            {
                let span = (part.pos().offset() as usize, part.end().offset() as usize);
                lint.span(
                    2321,
                    Severity::Style,
                    span,
                    "An array index is already arithmetic. Remove `$((` and `))`.",
                );
            }
        }
        Node::Arithm(ArithmExpr::Paren(_)) => paren(lint, id, keyed),
        _ => {}
    }
}

fn paren(lint: &mut Lint<'_, '_>, id: Id, keyed: &HashSet<&str>) {
    let tree = lint.tree;
    let Some(parent) = tree.parent(id) else {
        return;
    };
    match tree.node(parent) {
        Node::Arithm(ArithmExpr::Paren(_)) if counted(tree, id, keyed) => lint.at(
            2322,
            Severity::Style,
            id,
            "These are double parentheses. Remove one pair.",
        ),
        Node::Assign(assign) if assign_name(assign).is_some_and(|name| keyed.contains(name)) => {}
        Node::Command(Command::Arithm(_)) | Node::List("expr") | Node::Assign(_) => whole(lint, id),
        Node::Part(WordPart::Arithm(sum)) if !sum.bracket => whole(lint, id),
        _ => {}
    }
}

fn whole(lint: &mut Lint<'_, '_>, id: Id) {
    lint.at(
        2323,
        Severity::Style,
        id,
        "The whole expression needs no parentheses. Remove them.",
    );
}

fn counted(tree: &Tree<'_>, id: Id, keyed: &HashSet<&str>) -> bool {
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Arithm(_) | Node::Word(_) => {}
            Node::Part(WordPart::Param(param)) if param.naked_index() => {}
            Node::Assign(assign) => {
                return !assign_name(assign).is_some_and(|name| keyed.contains(name));
            }
            Node::Part(WordPart::Arithm(_))
            | Node::Command(Command::Arithm(_))
            | Node::List("expr")
            | Node::Elem(_) => return true,
            _ => return false,
        }
    }
    false
}

fn keyed<'a>(tree: &Tree<'a>) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        if let Node::Command(Command::Decl(decl)) = tree.node(id)
            && decl.args.iter().chain(&decl.assigns).any(|arg| {
                arg.value
                    .as_ref()
                    .and_then(literal)
                    .is_some_and(|text| text.starts_with('-') && text.contains('A'))
            })
        {
            names.extend(
                decl.args
                    .iter()
                    .chain(&decl.assigns)
                    .filter_map(assign_name),
            );
        }
    }
    names
}
