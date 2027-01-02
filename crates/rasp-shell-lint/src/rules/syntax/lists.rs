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

pub(super) fn lost_halves(script: &Script<'_>, found: &mut Found) {
    for (id, stmt) in script.stmts() {
        if let Some(Command::Binary(binary)) = &stmt.cmd
            && binary.op == Token::Or
        {
            let left = child(script, id, Role::Left).map(|left| last(script, left, is_pipe));
            let right = child(script, id, Role::Right).filter(|right| !script.is_negated(*right));
            if [left, right]
                .into_iter()
                .flatten()
                .any(|side| runs_test(script, side))
            {
                let at = offset(binary.op_pos);
                found.add(
                    2266,
                    (at, at + 1),
                    "a test prints nothing for a pipe to read, write || to run the next command when the test fails",
                );
            }
        }
        if stmt.background {
            let last = last(script, id, |_| true);
            if !script.is_negated(last) && runs_test(script, last) {
                let at = offset(stmt.semicolon);
                found.add(
                    2265,
                    (at, at + 1),
                    "a single & runs this test in the background and drops its result, write && to run the next command when the test holds",
                );
            }
        }
    }
}

const fn is_pipe(op: Token) -> bool {
    matches!(op, Token::Or | Token::OrAnd)
}

fn child(script: &Script<'_>, stmt: Id, role: Role) -> Option<Id> {
    let command = script.tree.children(stmt).find(|id| {
        matches!(
            script.tree.node(*id),
            Some(Node::Command(Command::Binary(_)))
        )
    })?;
    let mut sides = script.tree.children(command);
    sides.find(|id| script.tree.role(*id) == role)
}

fn last(script: &Script<'_>, stmt: Id, joins: fn(Token) -> bool) -> Id {
    let mut last = stmt;
    while let Some(Node::Stmt(node)) = script.tree.node(last)
        && matches!(&node.cmd, Some(Command::Binary(binary)) if joins(binary.op))
        && let Some(right) = child(script, last, Role::Right)
    {
        last = right;
    }
    last
}

fn runs_test(script: &Script<'_>, stmt: Id) -> bool {
    let Some(Node::Stmt(node)) = script.tree.node(stmt) else {
        return false;
    };
    match &node.cmd {
        Some(Command::Test(_)) => true,
        Some(Command::Call(call)) => script.call_of(stmt).is_some_and(|known| {
            known.is(&["test"]) || known.is(&["["]) && known.at == 0 && call.assigns.is_empty()
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_half_written_list_behind_a_test_is_named() {
        for (code, text, place) in [
            (2266, "[ \"$a\" ] | b", "1:10-1:11"),
            (2266, "b | c | [[ $a ]]", "1:7-1:8"),
            (2266, "! test \"$a\" | b", "1:13-1:14"),
            (2265, "[ \"$a\" ] & b", "1:10-1:11"),
            (2265, "b && [[ $a ]] &", "1:15-1:16"),
        ] {
            assert_eq!(places(code, "bash", text), [place], "{text}");
        }
        for text in [
            "[ \"$a\" ] |& b",
            "b | ! [ \"$a\" ]",
            "(( a )) | b",
            "{ [ \"$a\" ]; } | b",
            "[ \"$a\" ] && b &",
            "! [ \"$a\" ] &",
            "b & [ \"$a\" ]",
        ] {
            assert_eq!(places(2266, "bash", text), [""; 0], "{text}");
            assert_eq!(places(2265, "bash", text), [""; 0], "{text}");
        }
    }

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
