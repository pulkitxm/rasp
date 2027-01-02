use std::collections::{HashMap, HashSet};

use rasp_shell::Token;
use rasp_shell::ast::Command;

use crate::flow::Flow;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};

pub(super) fn after_the_end(script: &Script<'_>, found: &mut Found) {
    let Some(flow) = script.flow() else {
        return;
    };
    let first_jumps = first_jumps(script);
    for (id, stmt) in script.stmts() {
        let is_whole = !matches!(&stmt.cmd, Some(Command::Binary(binary))
                if matches!(binary.op, Token::AndAnd | Token::OrOr));
        if stmt.cmd.is_none()
            || stmt.negated
            || !is_whole
            || !is_unreached(flow, id)
            || has_unreached_parent(script, flow, id)
            || follows_jump(script, &first_jumps, id)
        {
            continue;
        }
        let (start, end) = script.span(id);
        let end = script
            .tree
            .children(id)
            .map(|part| script.span(part).1)
            .max()
            .unwrap_or(end);
        found.add(
            2317,
            (start, end),
            "nothing leads to this command, because the script or the function always ends before it",
        );
    }
}

fn is_unreached(flow: &Flow, stmt: Id) -> bool {
    flow.is_seen(stmt) && !flow.is_reached(stmt)
}

fn has_unreached_parent(script: &Script<'_>, flow: &Flow, stmt: Id) -> bool {
    script
        .tree
        .ancestors(stmt)
        .any(|id| matches!(script.tree.node(id), Some(Node::Stmt(_))) && is_unreached(flow, id))
}

fn first_jumps(script: &Script<'_>) -> HashMap<Id, Id> {
    let mut first = HashMap::new();
    let mut looked_at = HashSet::new();
    for call in script.named(&["break", "continue"]) {
        for around in script.tree.with_ancestors(call.id) {
            if !looked_at.insert(around) {
                break;
            }
            if let Some(parent) = script.tree.parent(around)
                && jumps(script, around)
            {
                let known = first.entry(parent).or_insert(around);
                *known = around.min(*known);
            }
        }
    }
    first
}

fn follows_jump(script: &Script<'_>, first_jumps: &HashMap<Id, Id>, stmt: Id) -> bool {
    script
        .tree
        .with_ancestors(stmt)
        .take_while(|id| script.tree.role(*id) != Role::FunctionBody)
        .any(|id| {
            let parent = script.tree.parent(id);
            let first = parent.and_then(|parent| first_jumps.get(&parent));
            first.is_some_and(|first| *first < id)
        })
}

fn is_loop(script: &Script<'_>, id: Id) -> bool {
    matches!(
        script.tree.node(id),
        Some(Node::Command(
            Command::For(_) | Command::While(_) | Command::Repeat(_)
        ))
    )
}

fn jumps(script: &Script<'_>, id: Id) -> bool {
    let mut has_jump = false;
    for inner in std::iter::once(id).chain(script.tree.inside(id)) {
        if let Some(call) = script.call(inner) {
            if call.is(&["exit", "return"]) {
                return false;
            }
            has_jump |= call.is(&["break", "continue"])
                && !script
                    .tree
                    .with_ancestors(inner)
                    .take_while(|around| script.tree.contains(id, *around))
                    .any(|around| is_loop(script, around));
        }
    }
    has_jump
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn commands_after_the_end_are_named() {
        for (text, place) in [
            ("exit; a", "1:7-1:8"),
            ("exit; { a; b; }", "1:7-1:16"),
            ("f() { return; a; }", "1:15-1:16"),
            ("f() { exit; }; f; a", "1:19-1:20"),
            ("if a; then exit; else exit; fi; b", "1:33-1:34"),
            ("exit && a", "1:9-1:10"),
            ("exit; a | b", "1:7-1:12"),
            (
                "while a; do break; done; if a; then exit; else exit; fi; b",
                "1:58-1:59",
            ),
        ] {
            assert_eq!(places(2317, "bash", text), [place], "{text}");
        }
        for text in [
            "(exit); a",
            "if a; then exit; fi; b",
            "for a in b; do continue; c; done",
            "exit; a && b",
            "exit; ! a",
            "f() { a; }; exit",
            "while true; do a; done; b",
        ] {
            assert_eq!(places(2317, "bash", text), [""; 0], "{text}");
        }
    }
}
