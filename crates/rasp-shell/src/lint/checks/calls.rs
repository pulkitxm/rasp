use super::super::context::continued;
use super::super::tree::Id;
use super::super::words::{assign_name, literal, param_name, sole_part};
use super::commands::{Cmd, leading};
use super::{Lint, Severity};
use crate::ast::{ParamExp, SubstForm, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if cmd.words.is_empty() {
        same_value(lint, cmd.id);
        return;
    }
    substitution(lint, cmd);
    match cmd.base().as_deref() {
        Some("ssh") => remote(lint, cmd),
        Some("sudo" | "doas" | "run0") => as_root(lint, cmd.id),
        _ => {}
    }
}

fn same_value(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    for id in tree.children(id) {
        let Node::Assign(assign) = tree.node(id) else {
            continue;
        };
        let Some(name) = assign_name(assign) else {
            continue;
        };
        let same = assign
            .value
            .as_ref()
            .and_then(lone_param)
            .is_some_and(|param| param.simple() && param_name(param) == Some(name));
        if same && !assign.append && assign.index.is_none() {
            let start = tree.span(id).0;
            lint.span(
                2269,
                Severity::Info,
                (start, start + name.len()),
                "Both sides name the same variable, so nothing changes. Remove this line.",
            );
        }
    }
}

fn lone_param(word: &Word) -> Option<&ParamExp> {
    let quoted = |part: &WordPart| matches!(part, WordPart::Single(_));
    match sole_part(word)? {
        WordPart::Param(param) if !word.parts.iter().any(quoted) => Some(param),
        _ => None,
    }
}

fn substitution(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let [(id, word)] = cmd.words.as_slice() else {
        return;
    };
    let [WordPart::Cmd(subst)] = word.parts.as_slice() else {
        return;
    };
    if continued(lint.tree, word) {
        return;
    }
    match subst.form {
        SubstForm::Parens => lint.at(
            2091,
            Severity::Warning,
            *id,
            "Remove `$()`, or use `eval` to run the output as a command.",
        ),
        SubstForm::Backquotes => lint.at(
            2092,
            Severity::Warning,
            *id,
            "Remove the backquotes, or use `eval` to run the output as a command.",
        ),
        _ => {}
    }
}

fn remote(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let args = cmd.rest();
    if args.len() < 2 || args.iter().any(|(_, word)| leading(word).starts_with('-')) {
        return;
    }
    let Some((id, word)) = args.last() else {
        return;
    };
    let [WordPart::Double(double)] = word.parts.as_slice() else {
        return;
    };
    let part = double
        .parts
        .iter()
        .position(|part| !matches!(part, WordPart::Lit(_)));
    if let Some(at) = part.filter(|_| !double.dollar)
        && let Some(id) = lint
            .tree
            .children(*id)
            .next()
            .and_then(|id| lint.tree.children(id).nth(at))
    {
        lint.at(
            2029,
            Severity::Info,
            id,
            "This expands here, before `ssh` sends it to the other computer.",
        );
    }
}

fn as_root(lint: &mut Lint<'_, '_>, id: Id) {
    let Some(Node::Stmt(stmt)) = lint.tree.parent(id).map(|id| lint.tree.node(id)) else {
        return;
    };
    for redir in &stmt.redirs {
        let (severity, skip, width) = match redir.op {
            Token::RdrOut => (Severity::Warning, 0, 1),
            Token::AppOut => (Severity::Warning, 0, 2),
            Token::RdrAll => (Severity::Warning, 1, 1),
            Token::AppAll => (Severity::Warning, 1, 2),
            Token::RdrIn => (Severity::Info, 0, 1),
            _ => continue,
        };
        if redir.fd.is_some() || literal(&redir.word).as_deref() == Some("/dev/null") {
            continue;
        }
        let start = redir.op_pos.offset() as usize + skip;
        lint.span(
            2024,
            severity,
            (start, start + width),
            "The redirect does not run as root, only the command does.",
        );
    }
}
