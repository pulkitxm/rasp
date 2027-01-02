use rasp_shell::Token;
use rasp_shell::ast::Command;

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};

pub(super) fn not_an_if(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::Binary(or) = command else {
            continue;
        };
        let Some(Command::Binary(and)) = &or.x.cmd else {
            continue;
        };
        let Some(stmt) = script.tree.parent(id) else {
            continue;
        };
        if or.op != Token::OrOr
            || and.op != Token::AndAnd
            || is_joined(script, stmt)
            || script.is_condition(id)
        {
            continue;
        }
        let mut sides = script.tree.children(id);
        let (Some(both), Some(last)) = (sides.next(), sides.next()) else {
            continue;
        };
        let middle = script
            .tree
            .children(both)
            .next()
            .and_then(|and| script.tree.children(and).nth(1));
        if !cannot_fail(script, last) && middle.is_some_and(|stmt| !is_test(script, stmt)) {
            let start = offset(and.op_pos);
            found.add(
                2015,
                (start, start + 2),
                "a && b || c is no if-then-else: c also runs when a succeeds and b fails",
            );
        }
    }
}

fn is_joined(script: &Script<'_>, stmt: Id) -> bool {
    matches!(script.tree.role(stmt), Role::Left | Role::Right)
        && script
            .tree
            .parent(stmt)
            .is_some_and(|command| !script.is_pipe(command))
}

fn cannot_fail(script: &Script<'_>, stmt: Id) -> bool {
    let Some(Node::Stmt(node)) = script.tree.node(stmt) else {
        return false;
    };
    let only_assigns = matches!(&node.cmd, Some(Command::Call(call)) if call.args.is_empty());
    node.negated
        || only_assigns
        || script.call_of(stmt).is_some_and(|call| {
            let name = call.name.rsplit('/').next().unwrap_or_default();
            matches!(name, ":" | "true" | "echo" | "printf" | "exit" | "return")
        })
}

fn is_test(script: &Script<'_>, stmt: Id) -> bool {
    let Some(Node::Stmt(node)) = script.tree.node(stmt) else {
        return false;
    };
    !node.negated
        && (matches!(node.cmd, Some(Command::Test(_)))
            || script
                .call_of(stmt)
                .is_some_and(|call| call.is(&["[", "test"])))
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_list_is_no_if() {
        for (text, place) in [
            ("a && b || c", "1:3-1:5"),
            ("x && a && b || { c; exit; }", "1:8-1:10"),
            ("a && [ b ] && c || d", "1:12-1:14"),
            ("a && ! [ b ] || c", "1:3-1:5"),
            ("a && b || echo x | c", "1:3-1:5"),
        ] {
            assert_eq!(places(2015, "bash", text), [place], "{text}");
        }
        for text in [
            "a && b || c || d",
            "a && b || c && d",
            "a && [ b ] || c",
            "a && b || exit 1",
            "a && b || x=$(c)",
            "a && b || ! c",
            "if a && b || c; then d; fi",
            "while (a && b || c); do d; done",
            "a || b && c",
        ] {
            assert_eq!(places(2015, "bash", text), [""; 0], "{text}");
        }
    }
}
