use std::collections::HashSet;

use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Cmd, stmt_span};
use super::cond::{is_one_test, is_test};
use super::status::{guarded, is_last};
use super::{Lint, Severity};
use crate::ast::{Command, Stmt, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id, exits: bool, split: &HashSet<usize>) {
    match lint.tree.node(id) {
        Node::Command(Command::Subshell(_)) => subshell(lint, id, split),
        Node::Stmt(stmt) if exits && stmt.negated && !stmt.background => ignored(lint, id),
        Node::List(_) if !exits => returns(lint, id),
        _ => {}
    }
}

fn command_of<'a>(tree: &Tree<'a>, stmt: Id) -> Option<(Id, &'a Command)> {
    tree.children(stmt).find_map(|id| match tree.node(id) {
        Node::Command(cmd) => Some((id, cmd)),
        _ => None,
    })
}

fn stmts(tree: &Tree<'_>, list: Id) -> Vec<Id> {
    tree.children(list)
        .filter(|id| matches!(tree.node(*id), Node::Stmt(_)))
        .collect()
}

fn only_tests(tree: &Tree<'_>, list: Id, split: &HashSet<usize>) -> bool {
    let found = stmts(tree, list);
    !found.is_empty() && found.iter().all(|id| tests(tree, *id, split))
}

fn tests(tree: &Tree<'_>, stmt: Id, split: &HashSet<usize>) -> bool {
    if matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.background) {
        return false;
    }
    match command_of(tree, stmt) {
        Some((id, Command::Binary(binary))) if matches!(binary.op, Token::AndAnd | Token::OrOr) => {
            let whole = usize::from(split.contains(&(binary.op_pos.offset() as usize)));
            stmts(tree, id)
                .iter()
                .take(2 - whole)
                .all(|id| tests(tree, *id, split))
        }
        Some((id, Command::Block(_) | Command::Subshell(_))) => tree
            .children(id)
            .find(|id| matches!(tree.node(*id), Node::List(_)))
            .is_some_and(|inner| only_tests(tree, inner, split)),
        _ => is_test(tree, stmt),
    }
}

fn subshell(lint: &mut Lint<'_, '_>, id: Id, split: &HashSet<usize>) {
    let tree = lint.tree;
    let Some(inside) = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::List(_)))
    else {
        return;
    };
    if !only_tests(tree, inside, split) {
        return;
    }
    let Some(parent) = tree.parent(id) else {
        return;
    };
    let Node::Stmt(stmt) = tree.node(parent) else {
        return;
    };
    let holder = tree.parent(parent);
    if holder.is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Coproc(_)))) {
        return;
    }
    let plain = stmt.redirs.is_empty() && !stmt.negated && !stmt.background;
    let branch = holder.is_some_and(|id| {
        matches!(tree.node(id), Node::List("cond" | "then" | "else" | "do"))
            && tree.ancestors(id).find_map(|id| match tree.node(id) {
                Node::Command(cmd) => Some(matches!(cmd, Command::If(_) | Command::While(_))),
                _ => None,
            }) == Some(true)
    });
    let body = holder.is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Func(_))));
    let single = matches!(stmts(tree, inside).as_slice(), [only]
        if is_one_test(tree, *only, split));
    let (code, message) = if plain && branch {
        (
            2233,
            "A test needs no subshell here. Remove the parentheses.",
        )
    } else if single && !body {
        (2234, "One test needs no subshell. Remove the parentheses.")
    } else {
        (2235, "Tests need no subshell. Group them with `{ ...; }`.")
    };
    let span = tree.span(id);
    lint.span(code, Severity::Style, span, message);
}

fn ignored(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(group) = tree.parent(id) else {
        return;
    };
    let Some(owner) = tree.parent(group) else {
        if !is_last(tree, id) {
            report_ignored(lint, id);
        }
        return;
    };
    let ends = is_last(tree, id);
    let body = |id: Id| {
        tree.parent(id)
            .and_then(|stmt| tree.parent(stmt))
            .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Func(_))))
    };
    let compound = tree
        .ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Command(_)));
    let unseen = match tree.node(group) {
        Node::List("then" | "else" | "do") => compound.is_some_and(|id| {
            !matches!(tree.node(id), Node::Command(Command::For(cmd)) if cmd.select) && !body(id)
        }),
        Node::List("block") => !ends || !body(owner),
        Node::List("cond" | "subshell") => !ends,
        _ => false,
    };
    let test_file = tree
        .ancestors(id)
        .any(|id| matches!(tree.node(id), Node::Command(Command::TestDecl(_))));
    if unseen && !test_file && !guarded(tree, id) {
        report_ignored(lint, id);
    }
}

fn report_ignored(lint: &mut Lint<'_, '_>, id: Id) {
    let start = lint.tree.span(id).0;
    let stop = lint.tree.statement(id).1;
    let fix = vec![
        Edit::head(start, 1, "", lint.mark(id)),
        Edit::tail(stop, 0, " && exit 1", lint.mark(id) + 1),
    ];
    lint.fixable(
        2251,
        Severity::Info,
        (start, start + 1),
        "`set -e` does not stop the script here. Add `|| exit 1`, or use `if`.",
        fix,
    );
}

fn returns(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let parent = tree.parent(id).map(|id| tree.node(id));
    let read = match (tree.node(id), parent) {
        (Node::List("do"), Some(Node::Command(Command::For(cmd)))) => !cmd.select,
        (Node::List("block" | "then" | "else" | "do" | "cond" | "subshell"), _)
        | (_, None | Some(Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)))) => true,
        _ => false,
    };
    if !read {
        return;
    }
    let mut moved = false;
    for stmt in tree.children(id) {
        let Node::Stmt(Stmt {
            negated: false,
            background: false,
            ..
        }) = tree.node(stmt)
        else {
            continue;
        };
        let Some((command, Command::Call(_))) = command_of(tree, stmt) else {
            continue;
        };
        let cmd = Cmd::new(tree, command);
        if !cmd.is("cd") {
            continue;
        }
        let back = matches!(cmd.words.as_slice(), [_, (_, word)]
            if matches!(literal(word).as_deref(), Some(".." | "-")));
        if !back {
            moved = true;
        } else if moved && cmd.first().as_deref() == Some("cd") {
            let span = stmt_span(tree, command);
            lint.span(
                2103,
                Severity::Info,
                span,
                "Use a subshell `( cd ...; ... )`, so there is no need to go back.",
            );
            return;
        }
    }
}
