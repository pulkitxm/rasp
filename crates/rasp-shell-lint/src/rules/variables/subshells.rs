use std::collections::{BTreeMap, BTreeSet};

use rasp_shell::ast::Command;

use super::{switches, unassigned};
use crate::dialect::Dialect;
use crate::events::{Action, Event, Events, Scope, ScopeKind};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node};

struct Open<'e> {
    scope: usize,
    written: BTreeMap<&'e str, usize>,
}

pub(super) fn lost_changes(script: &Script<'_>, found: &mut Found) {
    let events = script.events();
    let keeps_last = script.dialect == Dialect::Ksh || turns_on_lastpipe(script);
    let set_by_bats = if switches::is_bats(script) {
        unassigned::set_by_tools(script)
    } else {
        BTreeSet::new()
    };
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut lost: BTreeMap<&str, usize> = BTreeMap::new();
    let mut named = BTreeSet::new();
    for (at, event) in events.all.iter().enumerate() {
        let path = path_to(events, event.scope);
        while open.last().is_some_and(|last| !path.contains(&last.scope)) {
            close(script, events, &mut open, &mut lost, keeps_last);
        }
        for scope in path.iter().skip(open.len()) {
            open.push(Open {
                scope: *scope,
                written: BTreeMap::new(),
            });
        }
        let name = event.name.as_ref();
        if event.prefix || name == "IFS" || set_by_bats.contains(name) || event.attributes.function
        {
            continue;
        }
        if reads(event)
            && let Some(change) = lost.get(name).and_then(|change| events.all.get(*change))
            && is_seen_from(script, change, event.id)
            && script.tree.file_of(event.id) == 0
        {
            if script.tree.file_of(change.id) == 0 && named.insert((change.span, name)) {
                found.add(
                    2030,
                    place_of(script, change),
                    format!("this value of {name} ends with the subshell that sets it, and a later command reads {name}"),
                );
            }
            found.add(
                2031,
                event.span,
                format!(
                    "{name} got a value in a subshell before, and that value is not visible here"
                ),
            );
        }
        if event.action.writes() {
            _ = lost.remove(name);
            if let Some(last) = open.last_mut() {
                _ = last.written.entry(name).or_insert(at);
            }
        }
    }
}

fn place_of(script: &Script<'_>, change: &Event<'_>) -> (usize, usize) {
    match script.tree.node(change.id) {
        Some(Node::Command(Command::For(clause))) => {
            let (start, _) = script.span(change.id);
            let word = if clause.select { "select" } else { "for" };
            (start, start + word.len())
        }
        _ => change.span,
    }
}

fn reads(event: &Event<'_>) -> bool {
    event.action.reads()
        || matches!(event.action, Action::Write { append: true, .. })
        || event.action == Action::Declare && event.attributes.exported
}

fn path_to(events: &Events<'_>, scope: usize) -> Vec<usize> {
    let mut path: Vec<usize> = std::iter::successors(Some(scope), |scope| {
        events.scopes.get(*scope).and_then(|scope| scope.parent)
    })
    .collect();
    path.reverse();
    path
}

fn close<'e>(
    script: &Script<'_>,
    events: &Events<'_>,
    open: &mut Vec<Open<'e>>,
    lost: &mut BTreeMap<&'e str, usize>,
    keeps_last: bool,
) {
    let Some(closed) = open.pop() else {
        return;
    };
    let Some(scope) = events.scopes.get(closed.scope) else {
        return;
    };
    match scope.kind {
        ScopeKind::Script | ScopeKind::Function | ScopeKind::ProcessSubst => {}
        ScopeKind::Pipeline if keeps_last && is_last(script, scope) => {
            if let Some(outer) = open.last_mut() {
                outer.written.extend(closed.written);
            }
        }
        _ => lost.extend(closed.written),
    }
}

fn is_last(script: &Script<'_>, scope: &Scope) -> bool {
    script.pipeline(scope.id).last() == Some(&scope.id)
}

fn is_seen_from(script: &Script<'_>, change: &Event<'_>, read: Id) -> bool {
    let events = script.events();
    script.function_around(read).is_none_or(|function| {
        path_to(events, change.scope)
            .into_iter()
            .filter_map(|scope| events.scopes.get(scope))
            .any(|scope| scope.id == function)
    })
}

fn turns_on_lastpipe(script: &Script<'_>) -> bool {
    script.calls.iter().any(|call| {
        call.is(&["shopt"])
            && call.args().iter().any(|arg| arg.is("lastpipe"))
            && call.args().first().is_some_and(|arg| arg.is("-s"))
    })
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, places, places_with};

    #[test]
    fn a_change_in_a_subshell_is_lost() {
        let text = "x | while read -r a; do b=$a; done\necho $b";
        assert_eq!(places(2030, "bash", text), ["1:25-1:26"]);
        assert_eq!(places(2031, "bash", text), ["2:6-2:8"]);
        assert_eq!(places(2031, "ksh", text), [""; 0]);
        assert_eq!(
            places(2031, "bash", "(a=1); echo $a; a=2; echo $a; b=$(c=1); d=$c"),
            ["1:13-1:15", "1:43-1:45"]
        );
    }

    #[test]
    fn a_function_sees_only_its_own_subshells() {
        assert_eq!(places(2031, "bash", "(a=1); f() { echo $a; }"), [""; 0]);
        assert_eq!(
            places(2031, "bash", "f() { (a=1); echo $a; }"),
            ["1:19-1:21"]
        );
        assert_eq!(
            places_with(
                2031,
                "bash",
                "f() { b=$(. ./names; echo $c); echo $a; }",
                &Folder(&[("names", "a=1 c=2")])
            ),
            ["1:37-1:39"]
        );
    }
}
