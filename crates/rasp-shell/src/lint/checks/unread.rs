use super::super::tree::{Id, Tree};
use super::commands::{Cmd, flagged, stmt_span};
use super::pipes::pipeline;
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::token::Token;
use crate::walk::Node;

const DEAF: &[&str] = &[
    "alias", "basename", "bg", "cal", "cd", "chgrp", "chmod", "chown", "cp", "du", "echo",
    "export", "fg", "fuser", "getconf", "getopts", "ipcrm", "ipcs", "jobs", "kill", "ln", "locale",
    "ls", "mv", "printf", "ps", "pwd", "readlink", "realpath", "renice", "rm", "rmdir", "set",
    "sleep", "touch", "trap", "ulimit", "unalias", "uname",
];

pub(super) fn piped(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    for stage in pipeline(tree, id).unwrap_or_default().into_iter().skip(1) {
        if let Some(command) = deaf(tree, stage, true)
            && !runs_inside(tree, stage, true)
        {
            let span = stmt_span(tree, command);
            lint.span(
                2216,
                Severity::Warning,
                span,
                "This command does not read its input. Remove the pipe or use `xargs`.",
            );
        }
    }
}

pub(super) fn redirected(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Stmt(stmt) = tree.node(id) else {
        return;
    };
    let given = stmt
        .redirs
        .iter()
        .any(|redir| reads(redir.op) && redir.fd.as_ref().is_none_or(|fd| fd.value == "0"));
    if !given {
        return;
    }
    if let Some(command) = deaf(tree, id, false)
        && !runs_inside(tree, id, false)
    {
        let span = stmt_span(tree, command);
        lint.span(
            2217,
            Severity::Warning,
            span,
            "This command does not read its input. Remove the redirect or use `xargs`.",
        );
    }
}

const fn reads(op: Token) -> bool {
    matches!(
        op,
        Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc
    )
}

fn deaf(tree: &Tree<'_>, stmt: Id, input: bool) -> Option<Id> {
    if input && matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.negated) {
        return None;
    }
    let id = tree
        .children(stmt)
        .find(|id| matches!(tree.node(*id), Node::Command(_)))?;
    if let Node::Command(Command::Decl(decl)) = tree.node(id) {
        return (decl.variant.value == "export").then_some(id);
    }
    if !matches!(tree.node(id), Node::Command(Command::Call(_))) {
        return None;
    }
    let cmd = Cmd::new(tree, id);
    let name = cmd.name.as_deref()?.rsplit('/').next()?;
    let asks = match name {
        "cp" | "mv" | "rm" => flagged(cmd.args(), &["i", "interactive"]),
        "du" => input && flagged(cmd.args(), &["files0-from"]),
        _ => false,
    };
    (DEAF.contains(&name) && !asks).then_some(id)
}

fn runs_inside(tree: &Tree<'_>, stmt: Id, input: bool) -> bool {
    tree.children(stmt).any(|id| {
        let skipped = !input && matches!(tree.node(id), Node::Redirect(_));
        !skipped
            && tree.within(id).any(|id| match tree.node(id) {
                Node::Part(WordPart::Cmd(_)) => true,
                Node::Part(WordPart::Proc(proc)) => proc.op == Token::CmdIn,
                _ => false,
            })
    })
}
