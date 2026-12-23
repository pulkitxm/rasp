use super::super::tree::{Id, Tree};
use super::commands::stmt_span;
use super::pipes::pipeline;
use super::{Lint, Severity};
use crate::ast::{Command, Redirect, Stmt, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id) {
    match lint.tree.node(id) {
        Node::Stmt(stmt) if stmt.cmd.is_none() => alone(lint, id, stmt),
        Node::List(name) if name != "in" => appended(lint, id),
        _ => {}
    }
}

fn alone(lint: &mut Lint<'_, '_>, id: Id, stmt: &Stmt) {
    let tree = lint.tree;
    let Some(first) = stmt.redirs.first() else {
        return;
    };
    let parent = tree.parent(id);
    let piped = parent.is_some_and(|id| pipeline(tree, id).is_some())
        || parent
            .and_then(|id| tree.parent(id))
            .and_then(|id| tree.parent(id))
            .is_some_and(|id| pipeline(tree, id).is_some());
    let captured = parent.is_some_and(|list| {
        tree.parent(list)
            .is_some_and(|id| matches!(tree.node(id), Node::Part(WordPart::Cmd(_))))
            && tree.children(list).count() == 1
    });
    if piped || captured {
        return;
    }
    let span = (
        first.pos().offset() as usize,
        first.word.end().offset() as usize,
    );
    lint.span(
        2188,
        Severity::Warning,
        span,
        "This redirect has no command. Use `true` or `:` to create or empty a file.",
    );
}

fn last_stage(tree: &Tree<'_>, stmt: Id) -> Id {
    tree.children(stmt)
        .find_map(|id| pipeline(tree, id))
        .and_then(|stages| stages.last().copied())
        .unwrap_or(stmt)
}

fn target(tree: &Tree<'_>, stmt: Id) -> Option<(Id, String)> {
    let Node::Stmt(outer) = tree.node(stmt) else {
        return None;
    };
    if outer.negated || outer.background || outer.coprocess || outer.disown {
        return None;
    }
    let stage = last_stage(tree, stmt);
    let redirs = redirects(tree, stage);
    let redir = redirs
        .iter()
        .find(|redir| matches!(redir.op, Token::AppOut | Token::AppAll))?;
    let text = match redir.word.parts.as_slice() {
        [WordPart::Lit(lit)] => super::super::words::unescape(&lit.value, false).into_owned(),
        _ => tree
            .src
            .get(redir.word.pos().offset() as usize..redir.word.end().offset() as usize)?
            .trim_end_matches('\r')
            .to_owned(),
    };
    Some((stage, text))
}

fn redirects<'a>(tree: &Tree<'a>, stmt: Id) -> &'a [Redirect] {
    match tree.node(stmt) {
        Node::Stmt(stmt) => match &stmt.cmd {
            Some(Command::Func(func)) => &func.body.redirs,
            _ => &stmt.redirs,
        },
        _ => &[],
    }
}

fn appended(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    if tree
        .parent(id)
        .is_some_and(|id| matches!(tree.node(id), Node::CaseItem(_)))
    {
        return;
    }
    let mut run: Option<(Id, String, usize)> = None;
    for stmt in tree
        .children(id)
        .filter(|id| matches!(tree.node(*id), Node::Stmt(_)))
    {
        let found = target(tree, stmt);
        run = match (run.take(), found) {
            (Some((first, text, count)), Some((_, next))) if text == next => {
                if count == 2 {
                    grouped(lint, first);
                }
                Some((first, text, count + 1))
            }
            (_, found) => found.map(|(stage, text)| (stage, text, 1)),
        };
    }
}

fn grouped(lint: &mut Lint<'_, '_>, stage: Id) {
    let tree = lint.tree;
    let command = tree
        .children(stage)
        .find(|id| matches!(tree.node(*id), Node::Command(_)));
    let span = match (command, tree.node(stage)) {
        (Some(id), _) => stmt_span(tree, id),
        (None, Node::Stmt(stmt)) => (
            tree.span(stage).0,
            stmt.redirs
                .last()
                .map_or(0, |redir| redir.word.end().offset() as usize),
        ),
        _ => tree.span(stage),
    };
    lint.span(
        2129,
        Severity::Style,
        span,
        "Group these commands and redirect once: `{ first; second; } >> file`.",
    );
}
