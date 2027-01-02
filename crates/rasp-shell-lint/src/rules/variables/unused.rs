use std::collections::{BTreeMap, BTreeSet};

use rasp_shell::ast::Command;

use super::{names, switches, tables};
use crate::events::{Action, Event};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role};

pub(super) fn never_read(script: &Script<'_>, found: &mut Found) {
    if switches::is_ever_on(script, 'a', "allexport") {
        return;
    }
    let events = script.events();
    let tables = tables::names(script);
    let read: BTreeSet<&str> = events
        .all
        .iter()
        .filter(|event| is_use(script, event) && !tables::is_key(script, &tables, event.id))
        .map(|event| event.name.as_ref())
        .collect();
    let mut last = BTreeMap::new();
    for event in &events.all {
        if is_set(event) && !is_element_read(script, event) {
            _ = last.insert(event.name.as_ref(), event);
        }
    }
    for (name, event) in last {
        if read.contains(name)
            || name.starts_with('_')
            || names::is_used_by_the_shell(name)
            || script.tree.file_of(event.id) > 0
        {
            continue;
        }
        found.add(
            2034,
            place(script, event),
            format!("{name} is set here, but nothing in this script reads or exports it"),
        );
    }
}

fn is_use(script: &Script<'_>, event: &Event<'_>) -> bool {
    let is_in_title = script
        .tree
        .with_ancestors(event.id)
        .any(|id| script.tree.role(id) == Role::Name);
    if is_in_title {
        return false;
    }
    match event.action {
        Action::Write { append: true, .. } => true,
        Action::Element { .. } => {
            matches!(script.tree.node(event.id), Some(Node::Assign(assign)) if assign.append)
        }
        Action::ReadIfSet => event
            .command
            .and_then(|id| script.call(id))
            .is_none_or(|call| !call.is(&["test"])),
        Action::Unset => false,
        action => action.reads() || event.attributes.exported,
    }
}

fn is_set(event: &Event<'_>) -> bool {
    !event.prefix
        && !event.attributes.function
        && (event.action.writes() || event.action == Action::Declare)
}

fn is_element_read(script: &Script<'_>, event: &Event<'_>) -> bool {
    matches!(event.action, Action::Element { .. })
        && !matches!(script.tree.node(event.id), Some(Node::Assign(_)))
}

fn place(script: &Script<'_>, event: &Event<'_>) -> (usize, usize) {
    match script.tree.node(event.id) {
        Some(Node::Command(Command::For(clause))) => {
            let (start, _) = script.span(event.id);
            (start, start + if clause.select { 6 } else { 3 })
        }
        _ => event.span,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, places, places_with};

    #[test]
    fn a_variable_that_nothing_reads_is_named_once() {
        assert_eq!(places(2034, "bash", "a=1\nb=1\nb=2\necho $a"), ["3:1-3:2"]);
        assert_eq!(
            places(2034, "bash", "for i in 1; do :; done; read -r a b; echo $b"),
            ["1:1-1:4", "1:33-1:34"]
        );
        assert_eq!(places(2034, "bash", "f() { local a=1; }"), ["1:13-1:14"]);
        assert_eq!(
            places(2034, "bash", "((a = b)); let c=1; d[\"$x\"]=2"),
            ["1:5-1:6", "1:17-1:18", "1:21-1:28"]
        );
    }

    #[test]
    fn what_others_can_see_is_used() {
        assert_eq!(
            places(
                2034,
                "bash",
                "export a=1; b=1; export b; c=1 d; _e=1; PATH=x; f+=1"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2034, "bash", "a=1; b=2; trap 'echo $a' EXIT; PS1='${b}'"),
            [""; 0]
        );
        assert_eq!(
            places_with(
                2034,
                "bash",
                "a=1; b=1\n. ./x",
                &Folder(&[("x", "echo $a")])
            ),
            ["1:6-1:7"]
        );
    }
}
