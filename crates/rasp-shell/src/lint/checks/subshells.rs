use std::collections::HashMap;

use crate::ast::{Command, WordPart};
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::vars::{Use, Vars};
use crate::lint::words::literal;
use crate::lint::{Lint, Severity};
use crate::token::Token;
use crate::walk::Node;

struct Set<'v> {
    used: &'v Use<'v>,
    scopes: Vec<Id>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let tree = lint.tree;
    let last_stays = lint.shell == Shell::Ksh || has_lastpipe(tree);
    let mut events: Vec<(bool, &Use<'_>)> = vars
        .assigned
        .iter()
        .filter(|used| !used.safe)
        .chain(&vars.defaults)
        .map(|used| (true, used))
        .chain(vars.read.iter().map(|used| (false, used)))
        .filter(|(_, used)| !is_set_by_tools(used.name.as_ref(), vars.bats))
        .collect();
    events.sort_by_key(|(_, used)| used.order);
    let mut state: HashMap<&str, Set<'_>> = HashMap::new();
    for (sets, used) in events {
        let scopes = scopes(tree, used.at, last_stays);
        let known = state.get(used.name.as_ref());
        if sets {
            if known.is_none_or(|known| known.scopes != scopes) {
                drop(state.insert(used.name.as_ref(), Set { used, scopes }));
            }
            continue;
        }
        let Some(known) = known else {
            continue;
        };
        if known.scopes.iter().all(|scope| scopes.contains(scope))
            || !same_function(tree, used.at, known.used.at)
        {
            continue;
        }
        lint.span(
            2030,
            Severity::Info,
            known.used.span,
            format!("This change of `{}` ends with the subshell", used.name),
        );
        lint.span(
            2031,
            Severity::Info,
            used.span,
            format!(
                "`{}` was changed in a subshell, which is lost here",
                used.name
            ),
        );
    }
}

fn is_set_by_tools(name: &str, bats: bool) -> bool {
    matches!(name, "IFS" | "_")
        || (bats
            && matches!(
                name,
                "status" | "output" | "lines" | "stderr" | "stderr_lines"
            ))
}

fn same_function(tree: &Tree<'_>, reads: Id, sets: Id) -> bool {
    tree.ancestors(reads)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))))
        .is_none_or(|func| tree.ancestors(sets).any(|id| id == func))
}

fn has_lastpipe(tree: &Tree<'_>) -> bool {
    (0..tree.len()).any(|id| {
        matches!(tree.node(id), Node::Command(Command::Call(call))
            if call.args.first().and_then(literal).as_deref() == Some("shopt")
                && call.args.iter().any(|word| literal(word).as_deref() == Some("-s"))
                && call.args.iter().any(|word| literal(word).as_deref() == Some("lastpipe")))
    })
}

fn scopes(tree: &Tree<'_>, id: Id, last_stays: bool) -> Vec<Id> {
    std::iter::once(id)
        .chain(tree.ancestors(id))
        .filter(|id| is_scope(tree, *id, last_stays))
        .collect()
}

fn is_scope(tree: &Tree<'_>, id: Id, last_stays: bool) -> bool {
    match tree.node(id) {
        Node::Command(Command::Subshell(_) | Command::Coproc(_) | Command::TestDecl(_))
        | Node::Part(WordPart::Cmd(_)) => true,
        Node::Stmt(stmt) if matches!(stmt.cmd, Some(Command::Func(_))) => false,
        Node::Stmt(stmt) => stmt.background || stmt.coprocess || in_pipe(tree, id, last_stays),
        _ => false,
    }
}

fn in_pipe(tree: &Tree<'_>, id: Id, last_stays: bool) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    let Node::Command(Command::Binary(cmd)) = tree.node(parent) else {
        return false;
    };
    matches!(cmd.op, Token::Or | Token::OrAnd)
        && !tree.follows(id)
        && !(last_stays && tree.children(parent).last() == Some(id))
}
