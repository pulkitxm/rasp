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
    lost: bool,
}

#[derive(Default)]
struct State<'v> {
    sets: HashMap<&'v str, Set<'v>>,
    open: Vec<(Id, Vec<&'v Use<'v>>)>,
}

impl<'v> State<'v> {
    fn enter(&mut self, tree: &Tree<'_>, scope: Option<Id>) {
        let ended = |(open, _): &mut (Id, _)| scope.is_none_or(|id| !is_within(tree, id, *open));
        while let Some((_, sets)) = self.open.pop_if(ended) {
            for used in sets.into_iter().rev() {
                self.put(used, true);
            }
        }
        if let Some(id) = scope
            && self.open.last().is_none_or(|(open, _)| *open != id)
        {
            self.open.push((id, Vec::new()));
        }
    }

    fn set(&mut self, used: &'v Use<'v>, runs_here: bool) {
        self.put(used, false);
        if let Some((_, sets)) = self.open.last_mut().filter(|_| runs_here) {
            sets.push(used);
        }
    }

    fn put(&mut self, used: &'v Use<'v>, lost: bool) {
        _ = self.sets.insert(used.name.as_ref(), Set { used, lost });
    }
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
    let mut state = State::default();
    for (sets, used) in events {
        let place = scopes.get(used.at).copied().unwrap_or_default();
        state.enter(tree, place.scope);
        if sets {
            state.set(used, !place.in_function);
            continue;
        }
        let known = state.sets.get(used.name.as_ref());
        let Some(known) = known.filter(|known| known.lost) else {
            continue;
        };
        if !same_function(tree, used.at, known.used.at) {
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

#[derive(Clone, Copy, Default)]
struct Place {
    scope: Option<Id>,
    in_function: bool,
}

fn scopes(tree: &Tree<'_>, last_stays: bool) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::with_capacity(tree.len());
    for id in 0..tree.len() {
        let above = tree.parent(id).and_then(|id| places.get(id)).copied();
        let mut place = if is_scope(tree, id, last_stays) {
            Place {
                scope: Some(id),
                in_function: false,
            }
        } else {
            above.unwrap_or_default()
        };
        place.in_function |= matches!(tree.node(id), Node::Command(Command::Func(_)));
        places.push(place);
    }
    places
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
