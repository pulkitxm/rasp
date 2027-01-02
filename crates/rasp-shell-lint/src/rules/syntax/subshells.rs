use rasp_shell::Token;
use rasp_shell::ast::{Command, Stmt};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Place, Role};
use crate::words;

pub(super) fn around_tests(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::Subshell(shell) = command else {
            continue;
        };
        if !shell.stmts.iter().all(only_tests) {
            continue;
        }
        let Some((stmt, Some(Node::Stmt(outer)))) = script
            .tree
            .parent(id)
            .map(|stmt| (stmt, script.tree.node(stmt)))
        else {
            continue;
        };
        let span = script.span(id);
        let role = script.tree.role(stmt);
        if matches!(role, Role::Stmt(Place::Condition | Place::LoopCondition))
            && !outer.negated
            && outer.redirs.is_empty()
        {
            found.add(
                2233,
                span,
                "a condition needs no ( ), which only starts a further shell",
            );
        } else if role != Role::FunctionBody
            && matches!(shell.stmts.as_slice(), [stmt] if is_test(stmt) && !stmt.negated)
        {
            found.add(
                2234,
                span,
                "a single test needs no ( ), which only starts a further shell",
            );
        } else {
            found.add(
                2235,
                span,
                "{ ..; } groups these tests without starting a further shell",
            );
        }
    }
}

fn is_test(stmt: &Stmt) -> bool {
    match &stmt.cmd {
        Some(Command::Test(_)) => true,
        Some(Command::Call(call)) => call
            .args
            .first()
            .and_then(words::literal)
            .is_some_and(|name| matches!(name.as_ref(), "[" | "test")),
        _ => false,
    }
}

fn only_tests(stmt: &Stmt) -> bool {
    !stmt.background
        && match &stmt.cmd {
            Some(Command::Binary(binary)) => {
                matches!(binary.op, Token::AndAnd | Token::OrOr)
                    && only_tests(&binary.x)
                    && only_tests(&binary.y)
            }
            Some(Command::Block(block)) => block.stmts.iter().all(only_tests),
            Some(Command::Subshell(shell)) => shell.stmts.iter().all(only_tests),
            _ => is_test(stmt),
        }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_shell_for_tests_alone_is_reported() {
        assert_eq!(
            places(2233, "bash", "if ( [ a ] || [ b ] ); then :; fi"),
            ["1:4-1:22"]
        );
        assert_eq!(
            places(2234, "bash", "if ! ( [[ a ]] ); then :; fi"),
            ["1:6-1:17"]
        );
        assert_eq!(
            places(2235, "bash", "( [ a ] && { test b; } ) && c"),
            ["1:1-1:25"]
        );
        assert_eq!(
            places(2235, "bash", "( ! [ -d a ] ) && b"),
            ["1:1-1:15"]
        );
        assert_eq!(places(2234, "bash", "( ! test -d a )"), [""; 0]);
        for code in [2233, 2234, 2235] {
            for text in [
                "( [ a ] || b )",
                "( (( a )) )",
                "( [ a ] | [ b ] )",
                "( [ a ] & )",
                "( a=1 )",
            ] {
                assert_eq!(places(code, "bash", text), [""; 0], "{text}");
            }
        }
    }
}
