use super::flow::{Flow, bare};
use super::own_file;
use super::tree::Tree;
use crate::ast::{Command, Stmt, WordPart};
use crate::walk::Node;

pub(super) fn editable(tree: &Tree<'_>, flow: &Flow<'_>, length: usize) -> usize {
    let unsafe_anywhere = (0..tree.len()).any(|id| match tree.node(id) {
        Node::Part(WordPart::Double(quoted)) => quoted.dollar,
        node => own_file::reads(node),
    });
    if unsafe_anywhere {
        return 0;
    }
    let ends = tree.children(0).find_map(|id| match tree.node(id) {
        Node::Stmt(_) if flow.is_dead(id) => Some(tree.span(id).0),
        Node::Stmt(stmt) if leaves(stmt) => Some(tree.span(id).1),
        _ => None,
    });
    ends.unwrap_or(length)
}

fn leaves(stmt: &Stmt) -> bool {
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    let name = call.args.first().and_then(bare);
    !stmt.background
        && match name.as_deref() {
            Some("exit") => true,
            Some("exec") => call.args.len() > 1,
            _ => false,
        }
}
