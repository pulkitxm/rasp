use super::super::directive::body;
use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, literal, param_name};
use super::commands::stmt_span;
use super::pipes::{call_of, pipeline};
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::walk::Node;

pub(super) fn prefix(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let count = match tree.node(id) {
        Node::Command(Command::Call(call)) if !call.args.is_empty() => call.assigns.len(),
        Node::Command(Command::Decl(decl)) => decl.assigns.len(),
        _ => 0,
    };
    if count == 0 {
        return;
    }
    let mut uses = Vec::new();
    for child in tree.children(id) {
        expansions(tree, child, child, &mut uses);
    }
    for assigned in tree.children(id).take(count) {
        let Node::Assign(assign) = tree.node(assigned) else {
            continue;
        };
        let Some(name) = assign_name(assign).filter(|_| assign.index.is_none()) else {
            continue;
        };
        let mut found = false;
        for (_, part, _) in uses
            .iter()
            .filter(|(from, _, other)| *other == name && *from != assigned)
        {
            found = true;
            lint.at(
                2098,
                Severity::Warning,
                *part,
                "This expands before the assignment in front of the command.",
            );
        }
        if found {
            let start = tree.span(assigned).0;
            lint.span(
                2097,
                Severity::Warning,
                (start, start + name.len()),
                "Only the command sees this value, not the expansions on this line.",
            );
        }
    }
}

fn expansions<'a>(tree: &Tree<'a>, from: Id, id: Id, uses: &mut Vec<(Id, Id, &'a str)>) {
    match tree.node(id) {
        Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)) => return,
        Node::Part(WordPart::Param(param)) => {
            uses.extend(param_name(param).map(|name| (from, id, name)));
        }
        _ => {}
    }
    for child in tree.children(id) {
        expansions(tree, from, child, uses);
    }
}

pub(super) fn length(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(stages) = pipeline(tree, id) else {
        return;
    };
    let [first, second] = stages.as_slice() else {
        return;
    };
    let (Some(first), Some(second)) = (call_of(tree, *first), call_of(tree, *second)) else {
        return;
    };
    let ([_, (_, value)], [_, (_, flag)]) = (first.words.as_slice(), second.words.as_slice())
    else {
        return;
    };
    let part = match value.parts.as_slice() {
        [WordPart::Double(double)] if !double.dollar => match double.parts.as_slice() {
            [part] => part,
            _ => return,
        },
        [part] => part,
        _ => return,
    };
    if first.first().as_deref() == Some("echo")
        && second.first().as_deref() == Some("wc")
        && matches!(literal(flag).as_deref(), Some("-c" | "-m"))
        && matches!(
            part,
            WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)
        )
    {
        let span = (stmt_span(tree, first.id).0, stmt_span(tree, second.id).1);
        lint.span(
            2000,
            Severity::Style,
            span,
            "Use `${#name}` to count characters.",
        );
    }
}

pub(super) fn replaced(lint: &mut Lint<'_, '_>, id: Id, survives: bool) {
    let tree = lint.tree;
    let repeats = match tree.node(id) {
        Node::List("do") => !tree.parent(id).is_some_and(
            |id| matches!(tree.node(id), Node::Command(Command::For(cmd)) if cmd.select),
        ),
        Node::List("block" | "then") => false,
        _ if id == 0 => false,
        _ => return,
    };
    if survives {
        return;
    }
    let stmts: Vec<Id> = tree
        .children(id)
        .filter(|id| matches!(tree.node(*id), Node::Stmt(_)))
        .collect();
    let last = if repeats {
        Some(stmts.len())
    } else {
        stmts.iter().rposition(|id| !harmless(tree, *id))
    };
    for stmt in stmts.iter().take(last.unwrap_or_default()) {
        if let Some(cmd) = call_of(tree, *stmt).filter(|_| plain(tree, *stmt))
            && cmd.first().as_deref() == Some("exec")
            && cmd.words.len() > 1
        {
            let span = stmt_span(tree, cmd.id);
            lint.span(
                2093,
                Severity::Warning,
                span,
                "`exec` replaces the shell, so the commands after it do not run.",
            );
        }
    }
}

fn plain(tree: &Tree<'_>, id: Id) -> bool {
    matches!(tree.node(id), Node::Stmt(stmt)
        if !stmt.negated && !stmt.background && !stmt.coprocess && !stmt.disown)
        && !annotated(tree, id)
}

fn annotated(tree: &Tree<'_>, id: Id) -> bool {
    tree.children(id)
        .any(|id| matches!(tree.node(id), Node::Comment(comment) if body(&comment.text).is_some()))
        && tree
            .children(0)
            .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
            != Some(id)
}

fn harmless(tree: &Tree<'_>, id: Id) -> bool {
    plain(tree, id)
        && call_of(tree, id).is_some_and(|cmd| {
            cmd.words.is_empty()
                || matches!(
                    cmd.name.as_deref(),
                    Some("echo" | "printf" | "exit" | "return" | ":")
                )
        })
}
