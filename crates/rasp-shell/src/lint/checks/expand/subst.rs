use super::super::super::context::{Context, context};
use super::super::super::words::{literal, plain_command};
use super::{Lint, Severity};
use crate::ast::{CmdSubst, Command, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Part(WordPart::Cmd(subst)) = tree.node(id) else {
            continue;
        };
        if subst.stmts.is_empty() || numbers(subst) {
            continue;
        }
        if matches!(
            context(tree, lint.shell, id),
            Context::Argument | Context::Redirect
        ) {
            lint.at(
                2046,
                Severity::Warning,
                id,
                "Quote this substitution, or its output is split into words.",
            );
        }
    }
}

fn numbers(subst: &CmdSubst) -> bool {
    let [stmt] = subst.stmts.as_slice() else {
        return false;
    };
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    let name = call.args.get(usize::from(
        call.args
            .first()
            .and_then(literal)
            .is_some_and(|name| plain_command(&name)),
    ));
    !stmt.negated
        && !stmt.background
        && name
            .and_then(literal)
            .is_some_and(|name| matches!(name.as_str(), "seq" | "pgrep"))
}
