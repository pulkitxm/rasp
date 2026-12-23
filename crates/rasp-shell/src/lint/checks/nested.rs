use std::collections::HashSet;

use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Cmd, stmt_span};
use super::cond::is_test;
use super::status::{guarded, is_last};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, Stmt, WordPart};
use crate::lint::fix::Edit;
use crate::lint::flow::is_assign_op;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id, exits: bool) {
    match lint.tree.node(id) {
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

pub(super) fn subshells(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut tested = HashSet::new();
    let mut assigned = tree.len();
    let mut found = Vec::new();
    for id in (0..tree.len()).rev() {
        if assigns(tree, id) {
            assigned = id;
        }
        match tree.node(id) {
            Node::List(_) if tree.after(id) <= assigned && only_tests(tree, id, &tested) => {
                _ = tested.insert(id);
            }
            Node::Command(Command::Subshell(_)) => {
                let inside = list_in(tree, id).filter(|inside| tested.contains(inside));
                found.extend(inside.map(|inside| (id, inside)));
            }
            _ => {}
        }
    }
    for (id, inside) in found {
        subshell(lint, id, inside);
    }
}

fn list_in(tree: &Tree<'_>, id: Id) -> Option<Id> {
    tree.children(id)
        .find(|id| matches!(tree.node(*id), Node::List(_)))
}

fn only_tests(tree: &Tree<'_>, list: Id, tested: &HashSet<Id>) -> bool {
    let found = stmts(tree, list);
    !found.is_empty() && found.iter().all(|id| tests(tree, *id, tested))
}

fn tests(tree: &Tree<'_>, stmt: Id, tested: &HashSet<Id>) -> bool {
    if matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.background) {
        return false;
    }
    match command_of(tree, stmt) {
        Some((id, Command::Binary(binary))) if matches!(binary.op, Token::AndAnd | Token::OrOr) => {
            stmts(tree, id)
                .iter()
                .take(2)
                .all(|id| tests(tree, *id, tested))
        }
        Some((id, Command::Block(_) | Command::Subshell(_))) => {
            list_in(tree, id).is_some_and(|inner| tested.contains(&inner))
        }
        _ => is_test(tree, stmt),
    }
}

fn assigns(tree: &Tree<'_>, id: Id) -> bool {
    match tree.node(id) {
        Node::Part(WordPart::Param(param)) => param
            .exp
            .as_ref()
            .is_some_and(|exp| matches!(exp.op, Token::Assgn | Token::ColAssgn)),
        Node::Arithm(expr) => {
            let changes = match expr {
                ArithmExpr::Binary(expr) => is_assign_op(expr.op),
                ArithmExpr::Unary(expr) => matches!(expr.op, Token::AddAdd | Token::SubSub),
                _ => false,
            };
            changes
                && tree
                    .ancestors(id)
                    .map(|id| tree.node(id))
                    .find(|node| !matches!(node, Node::Arithm(_)))
                    .is_some_and(|node| matches!(node, Node::Part(WordPart::Arithm(_))))
        }
        _ => false,
    }
}

fn subshell(lint: &mut Lint<'_, '_>, id: Id, inside: Id) {
    let tree = lint.tree;
    let annotated = stmts(tree, inside)
        .first()
        .is_some_and(|first| lint.directives.annotates(tree.span(*first).0));
    if annotated {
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
        if !matches!(tree.node(*only), Node::Stmt(stmt) if stmt.negated) && is_test(tree, *only));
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
    let rest = lint.tree.src.get(start + 1..).unwrap_or_default();
    let again = rest.trim_start_matches([' ', '\t']);
    let stop = if again.starts_with("! ") {
        lint.tree.src.len() - again.len() + 1
    } else {
        lint.tree.statement(id).1
    };
    let fix = vec![
        Edit::head(start, 1, "", lint.first_mark(id)),
        Edit::tail(stop, 0, " && exit 1", lint.first_mark(id) + 1),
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
