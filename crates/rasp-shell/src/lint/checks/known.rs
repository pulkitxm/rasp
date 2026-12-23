use super::super::tree::Id;
use super::super::words::unescape;
use super::commands::{Cmd, stmt_span};
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::lint::names;
use crate::walk::Node;

pub(super) fn known(word: &Word) -> Option<String> {
    let [WordPart::Lit(lit)] = word.parts.as_slice() else {
        return None;
    };
    let text = unescape(&lit.value, false);
    names::UTILITIES
        .contains(&text.as_ref())
        .then(|| text.into_owned())
}

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    let Node::Command(Command::Call(call)) = tree.node(cmd.id) else {
        return;
    };
    let [assign] = call.assigns.as_slice() else {
        return;
    };
    if assign.value.as_ref().and_then(known).is_none()
        || call
            .args
            .first()
            .is_some_and(|word| super::commands::leading(word).starts_with('-'))
    {
        return;
    }
    let redirected = tree
        .parent(cmd.id)
        .is_some_and(|id| matches!(tree.node(id), Node::Stmt(stmt) if !stmt.redirs.is_empty()));
    let span = if call.args.is_empty() && !redirected {
        let (start, stop) = tree.span(cmd.id);
        let text = tree.src.get(start..stop).unwrap_or_default();
        let name = text.find('=').and_then(|at| text.get(..at)).unwrap_or(text);
        (start, start + name.trim_end_matches('+').len())
    } else {
        stmt_span(tree, cmd.id)
    };
    lint.span(
        2209,
        Severity::Warning,
        span,
        "This stores the name of a command. Use `$(...)` for its output, or quote the name.",
    );
}

pub(super) fn redirect(lint: &mut Lint<'_, '_>, id: Id) {
    let Node::Redirect(redir) = lint.tree.node(id) else {
        return;
    };
    if !redir.is_hdoc()
        && redir.op != crate::token::Token::WordHdoc
        && known(&redir.word).is_some_and(|name| name != "file")
        && let Some((word, _)) = lint.tree.words(id).next()
    {
        lint.at(
            2238,
            Severity::Warning,
            word,
            "This redirects to a file with the name of a command. Use `|` or quote the name.",
        );
    }
}
