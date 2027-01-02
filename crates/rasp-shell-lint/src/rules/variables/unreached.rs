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
    let jump_calls: Vec<Id> = script
        .named(&["break", "continue"])
        .map(|call| call.id)
        .collect();
    for (id, stmt) in script.stmts() {
        let is_whole = !matches!(&stmt.cmd, Some(Command::Binary(binary))
                if matches!(binary.op, Token::AndAnd | Token::OrOr));
        if stmt.cmd.is_none()
            || stmt.negated
            || !is_whole
            || !is_unreached(flow, id)
            || has_unreached_parent(script, flow, id)
            || follows_jump(script, &jump_calls, id)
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

fn follows_jump(script: &Script<'_>, jump_calls: &[Id], stmt: Id) -> bool {
    let around: Vec<(Id, Id)> = script
        .tree
        .with_ancestors(stmt)
        .take_while(|id| script.tree.role(*id) != Role::FunctionBody)
        .filter_map(|id| Some((script.tree.parent(id)?, id)))
        .collect();
    jump_calls.iter().any(|call| {
        let mut holders = script.tree.with_ancestors(*call);
        holders.any(|before| {
            let parent = script.tree.parent(before);
            let is_before = around
                .iter()
                .any(|(outer, id)| Some(*outer) == parent && before < *id);
            is_before && jumps(script, before)
        })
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
