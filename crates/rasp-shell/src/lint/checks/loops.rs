use super::super::tree::{Id, Tree};
use super::commands::{Cmd, leading};
use super::pipes::{call_of, pipeline};
use super::{Lint, Severity};
use crate::ast::{Command, Loop, WordPart};
use crate::walk::Node;

const READERS: &[&str] = &["awk", "cat", "cut", "egrep", "fgrep", "grep", "sed", "sort"];

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Command(Command::For(cmd)) = tree.node(id) else {
        return;
    };
    let Loop::Words(iter) = &cmd.header else {
        return;
    };
    let [word] = iter.items.as_slice() else {
        return;
    };
    let ([WordPart::Cmd(subst)], false) = (word.parts.as_slice(), cmd.select) else {
        return;
    };
    let [stmt] = subst.stmts.as_slice() else {
        return;
    };
    let Some(part) = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::List("in")))
        .and_then(|list| tree.children(list).next())
        .and_then(|word| tree.children(word).next())
    else {
        return;
    };
    let Some(inner) = tree
        .children(part)
        .next()
        .and_then(|list| tree.children(list).find(|id| is_stmt(tree, *id)))
    else {
        return;
    };
    let names = stages(tree, inner);
    let single = !matches!(stmt.cmd, Some(Command::Binary(_)));
    let Some(first) = names.first() else {
        return;
    };
    let (code, severity, message) = match first.first().as_deref() {
        Some("find") if single => (
            2044,
            Severity::Warning,
            "Use `find -exec` or a `while read` loop. File names can hold spaces.",
        ),
        Some("ls") if single => (
            2045,
            if first
                .rest()
                .iter()
                .any(|(_, word)| leading(word).starts_with('-'))
            {
                Severity::Warning
            } else {
                Severity::Error
            },
            "Use a pattern such as `for f in *` in place of `ls`.",
        ),
        _ if names.iter().all(|cmd| {
            cmd.name
                .as_deref()
                .is_some_and(|name| READERS.contains(&name.rsplit('/').next().unwrap_or_default()))
        }) =>
        {
            (
                2013,
                Severity::Info,
                "This loops over words. Use `while IFS= read -r line` to read lines.",
            )
        }
        _ => return,
    };
    lint.at(code, severity, part, message);
}

fn is_stmt(tree: &Tree<'_>, id: Id) -> bool {
    matches!(tree.node(id), Node::Stmt(_))
}

fn stages<'a>(tree: &Tree<'a>, stmt: Id) -> Vec<Cmd<'a>> {
    let stages = tree
        .children(stmt)
        .find_map(|id| pipeline(tree, id))
        .unwrap_or_else(|| vec![stmt]);
    let calls: Option<Vec<Cmd<'a>>> = stages.iter().map(|id| call_of(tree, *id)).collect();
    calls.unwrap_or_default()
}
