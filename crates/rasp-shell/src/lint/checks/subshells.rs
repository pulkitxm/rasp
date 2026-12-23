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
    scope: Option<Id>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let tree = lint.tree;
    let last_stays = last_stays(tree, Some(lint.shell));
    let mut events: Vec<(bool, &Use<'_>)> = vars
        .assigned
        .iter()
        .filter(|used| !used.safe)
        .chain(&vars.defaults)
        .map(|used| (true, used))
        .chain(vars.read.iter().map(|used| (false, used)))
        .filter(|(_, used)| !matches!(used.name.as_ref(), "IFS" | "_"))
        .collect();
    events.sort_by_key(|(_, used)| used.order);
    let scopes = scopes(tree, last_stays);
    let mut state: HashMap<&str, Set<'_>> = HashMap::new();
    for (sets, used) in events {
        let scope = scopes.get(used.at).copied().flatten();
        let known = state.get(used.name.as_ref());
        if sets {
            if known.is_none_or(|known| known.scope != scope) {
                _ = state.insert(used.name.as_ref(), Set { used, scope });
            }
            continue;
        }
        let Some(known) = known else {
            continue;
        };
        if known
            .scope
            .is_none_or(|scope| is_within(tree, used.at, scope))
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

fn same_function(tree: &Tree<'_>, reads: Id, sets: Id) -> bool {
    tree.ancestors(reads)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))))
        .is_none_or(|func| sets != func && is_within(tree, sets, func))
}

pub(in crate::lint) fn last_stays(tree: &Tree<'_>, shell: Option<Shell>) -> bool {
    shell == Some(Shell::Ksh) || has_lastpipe(tree)
}

fn has_lastpipe(tree: &Tree<'_>) -> bool {
    (0..tree.len()).any(|id| {
        matches!(tree.node(id), Node::Command(Command::Call(call))
            if call.args.first().and_then(literal).as_deref() == Some("shopt")
                && call.args.iter().any(|word| literal(word).as_deref() == Some("-s"))
                && call.args.iter().any(|word| literal(word).as_deref() == Some("lastpipe")))
    })
}

fn is_within(tree: &Tree<'_>, id: Id, outer: Id) -> bool {
    (outer..tree.after(outer)).contains(&id)
}

fn scopes(tree: &Tree<'_>, last_stays: bool) -> Vec<Option<Id>> {
    let mut scopes: Vec<Option<Id>> = Vec::with_capacity(tree.len());
    for id in 0..tree.len() {
        let above = || scopes.get(tree.parent(id)?).copied().flatten();
        let scope = is_scope(tree, id, last_stays).then_some(id).or_else(above);
        scopes.push(scope);
    }
    scopes
}

fn is_scope(tree: &Tree<'_>, id: Id, last_stays: bool) -> bool {
    match tree.node(id) {
        Node::Command(Command::Subshell(_) | Command::Coproc(_) | Command::TestDecl(_)) => true,
        Node::Part(WordPart::Cmd(subst)) => subst.forks(),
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
