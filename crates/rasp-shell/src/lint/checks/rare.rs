use super::super::tree::Id;
use super::super::vars::name_span;
use super::super::words::literal;
use super::commands::{Cmd, has_glob, stmt_span};
use super::expand::glob_spans;
use super::pipes::pipeline;
use super::{Lint, Severity};
use crate::ast::{CallExpr, Command, WordPart};
use crate::lint::names;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Binary(_)) => piped_value(lint, id),
            Node::Command(Command::Call(call)) if !call.args.is_empty() => {
                let cmd = Cmd::new(tree, id);
                option_command(lint, id, call);
                switched_user(lint, &cmd);
                folder(lint, &cmd);
                remote_text(lint, &cmd);
                early_names(lint, &cmd);
            }
            _ => {}
        }
    }
}

fn piped_value(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(first) = pipeline(tree, id).and_then(|stages| stages.first().copied()) else {
        return;
    };
    let mut span: Option<(usize, usize)> = None;
    for id in tree.children(first) {
        let part = match tree.node(id) {
            Node::Command(Command::Call(call)) if call.args.is_empty() => {
                let names = tree.children(id).filter_map(|id| match tree.node(id) {
                    Node::Assign(assign) => Some(name_span(tree, id, assign)),
                    _ => None,
                });
                names.reduce(|all, next| (all.0, next.1))
            }
            Node::Redirect(_) => Some(tree.span(id)),
            _ => return,
        };
        span = match (span, part) {
            (Some(all), Some(part)) => Some((all.0.min(part.0), all.1.max(part.1))),
            (all, part) => all.or(part),
        };
    }
    let assigns = tree.children(first).any(|id| {
        matches!(tree.node(id), Node::Command(Command::Call(call)) if !call.assigns.is_empty())
    });
    if let Some(span) = span.filter(|_| assigns) {
        lint.span(
            2036,
            Severity::Warning,
            span,
            "This sets the variable to the text and pipes nothing. Use `x=$(a | b)` to keep the output.",
        );
    }
}

fn option_command(lint: &mut Lint<'_, '_>, id: Id, call: &CallExpr) {
    let odd = call.args.first().is_some_and(|word| {
        has_glob(word)
            || matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('-'))
    });
    if odd && call.assigns.len() == 1 {
        lint.span(
            2037,
            Severity::Error,
            stmt_span(lint.tree, id),
            "This runs the option as a command. Use `x=$(command -option)` to keep the output.",
        );
    }
}

fn switched_user(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    if cmd.base().as_deref() != Some("su") || cmd.rest().len() > 1 {
        return;
    }
    let redirected = tree
        .parent(cmd.id)
        .is_some_and(|id| matches!(tree.node(id), Node::Stmt(stmt) if !stmt.redirs.is_empty()));
    let fed = tree
        .ancestors(cmd.id)
        .take_while(|id| {
            matches!(
                tree.node(*id),
                Node::Stmt(_) | Node::Command(Command::Binary(_))
            )
        })
        .any(|id| pipeline(tree, id).is_some());
    if !redirected && !fed {
        lint.span(
            2117,
            Severity::Info,
            stmt_span(tree, cmd.id),
            "The next commands run after this shell ends, as the old user. Use `su -c` or `sudo`.",
        );
    }
}

fn folder(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if cmd.first().as_deref() == Some("./") {
        lint.span(
            2083,
            Severity::Error,
            stmt_span(lint.tree, cmd.id),
            "Remove the space after `./`.",
        );
    }
}

fn remote_text(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    if cmd.base().as_deref() != Some("ssh") {
        return;
    }
    let texts = tree
        .parent(cmd.id)
        .into_iter()
        .flat_map(|stmt| tree.children(stmt));
    for id in texts {
        let Node::Redirect(redir) = tree.node(id) else {
            continue;
        };
        let expands = redir.body().is_some_and(|body| {
            body.parts
                .iter()
                .any(|part| !matches!(part, WordPart::Lit(_)))
        });
        if redir.is_hdoc() && expands {
            let end = redir.word.end().offset() as usize;
            lint.span(
                2087,
                Severity::Warning,
                (redir.word.pos().offset() as usize, end),
                "Expansions in this text run here, not on the other host. Quote the word to send them.",
            );
        }
    }
}

fn early_names(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let named = cmd.name.as_deref().map(|name| name.rsplit('/').next());
    if named.flatten() != Some("find") {
        return;
    }
    let mut running = false;
    for (id, word) in cmd.args() {
        let text = literal(word);
        match text.as_deref() {
            Some(word) if names::FIND_RUNS.contains(&word) => running = true,
            Some(";" | "+") => running = false,
            _ if running => replaced(lint, *id),
            _ => {}
        }
    }
}

fn replaced(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    for part in tree.children(id) {
        let (start, stop) = tree.span(part);
        let spans = match tree.node(part) {
            Node::Part(WordPart::Cmd(_) | WordPart::Glob(_)) => vec![(start, stop)],
            Node::Part(WordPart::Lit(_)) => glob_spans(tree.text((start, stop)))
                .into_iter()
                .map(|(from, to)| (start + from, start + to))
                .collect(),
            _ => Vec::new(),
        };
        for span in spans {
            lint.span(
                2014,
                Severity::Info,
                span,
                "This runs once, before `find` knows any file. Use `sh -c` to run it for each file.",
            );
        }
    }
}
