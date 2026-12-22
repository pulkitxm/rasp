use super::super::super::tree::{Id, Tree};
use super::flat::named_argument;
use super::{Lint, Severity};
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
            lint.span(
                2088,
                Severity::Warning,
                found,
                "Quotes keep `~` as text. Use `$HOME`, or leave `~/` outside the quotes.",
            );
        }
    }
}

fn quoted_home(tree: &Tree<'_>, id: Id, part: &WordPart) -> Option<(usize, usize)> {
    let span = tree.span(id);
    match part {
        WordPart::Single(single) if !single.dollar => {
            single.value.starts_with("~/").then_some(span)
        }
        WordPart::Double(double) if !double.dollar => {
            let start = span.0 + 1;
            let text = tree.text((start, span.1.saturating_sub(1)));
            let mut last = ' ';
            let size = text.find(|c| {
                let ends = last != '\\' && matches!(c, '“' | '”' | '$' | '`');
                last = if last == '\\' { ' ' } else { c };
                ends
            });
            let head = text.get(..size.unwrap_or(text.len()))?;
            let home = head.starts_with(['~', '\\']) && head.replace("\\\n", "").starts_with("~/");
            home.then_some((start, start + head.len()))
        }
        _ => None,
    }
}

fn names_file(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Assign(_) => !named_argument(tree, parent),
        Node::Redirect(redir) => !redir.is_hdoc(),
        Node::Part(_) | Node::List("orig" | "with") => false,
        Node::Arithm(_) => tree
            .parent(parent)
            .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Let(_)))),
        _ => true,
    }
}
