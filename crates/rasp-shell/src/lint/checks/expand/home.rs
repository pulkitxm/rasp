use super::super::super::tree::{Id, Tree};
use super::{Lint, Severity, mark};
use crate::ast::{Command, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Word(word) = tree.node(id)
            && let Some(first) = word.parts.first()
            && let Some(first_id) = tree.children(id).next()
            && names_file(tree, id)
            && let Some(found) = quoted_home(tree, first_id, first)
        {
            mark(
                lint,
                2088,
                Severity::Warning,
                found,
                "Quotes keep `~` as text. Use `$HOME`, or leave `~/` outside the quotes.",
            );
        }
    }
}

fn quoted_home(tree: &Tree<'_>, id: Id, part: &WordPart) -> Option<Id> {
    match part {
        WordPart::Single(single) if !single.dollar => single.value.starts_with("~/").then_some(id),
        WordPart::Double(double) if !double.dollar => match double.parts.first() {
            Some(WordPart::Lit(lit)) if lit.value.starts_with("~/") => tree.children(id).next(),
            _ => None,
        },
        _ => None,
    }
}

fn names_file(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Redirect(redir) => !redir.is_hdoc(),
        Node::Part(_) | Node::List("orig" | "with") => false,
        Node::Arithm(_) => tree
            .parent(parent)
            .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Let(_)))),
        _ => true,
    }
}
