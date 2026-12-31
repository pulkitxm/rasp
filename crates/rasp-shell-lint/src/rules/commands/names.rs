use rasp_shell::Token;
use rasp_shell::ast::{Command, WordPart};

use super::{name_end, whole};
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role, offset};

pub(super) fn functions(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::Func(func) = command else {
            continue;
        };
        if !func.rsrv_word {
            continue;
        }
        let (code, message) = match (script.dialect, func.parens) {
            (Dialect::Sh | Dialect::Dash, true) => (
                2112,
                "sh does not know the word function, name() { ...; } is enough",
            ),
            (Dialect::Sh | Dialect::Dash, false) => (
                2113,
                "sh does not know the word function, write name() { ...; }",
            ),
            (Dialect::Ksh, true) => (
                2111,
                "ksh does not take function and () together, leave one of them out",
            ),
            _ => continue,
        };
        found.add(code, (script.span(id).0, offset(func.body.end())), message);
    }
}

const PROGRAMS: &[&str] = &[
    "awk", "basename", "cat", "cp", "cut", "date", "dirname", "echo", "egrep", "env", "eval",
    "exec", "expr", "find", "grep", "head", "kill", "ln", "ls", "mkdir", "mv", "printf", "read",
    "rm", "sed", "set", "sh", "sort", "split", "tail", "tee", "test", "touch", "tr", "type",
    "uniq", "unset", "wc", "which", "xargs",
];

pub(super) fn values(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        if script.tree.role(id) != Role::Assign || assign.append {
            continue;
        }
        let is_program = assign.value.as_ref().is_some_and(|value| {
            matches!(value.parts.as_slice(), [WordPart::Lit(lit)] if PROGRAMS.contains(&lit.value.as_str()))
        });
        if is_program {
            let (start, end) = script.span(id);
            let started = script
                .tree
                .parent(id)
                .and_then(|command| script.call(command));
            found.add(
                2209,
                started.map_or_else(
                    || (start, name_end(assign).unwrap_or(end)),
                    |call| whole(script, call),
                ),
                "this keeps the name of a program, $(...) keeps what the program prints",
            );
        }
    }
}

pub(super) fn joined_tests(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::Binary(binary) = command else {
            continue;
        };
        if !matches!(binary.op, Token::AndAnd | Token::OrOr) {
            continue;
        }
        let first = script.tree.children(id).next();
        let is_open = first
            .and_then(|stmt| script.call_of(stmt))
            .is_some_and(|call| {
                call.is(&["["]) && !call.args().last().is_some_and(|last| last.is("]"))
            });
        if is_open && binary.op == Token::AndAnd {
            let at = offset(binary.op_pos);
            found.add(
                2107,
                (at, at + 2),
                "[ ends before &&, use one [ ... ] for each side",
            );
        }
    }
}

pub(super) fn options_alone(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls().filter(|call| call.at == 0) {
        if let Some(name) = call.command()
            && name.word.is_some_and(|word| {
                matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('-'))
            })
        {
            found.add(
                2215,
                script.span(name.id),
                "an option stands here as a command, the line before may need a \\ at its end",
            );
        }
    }
}

pub(super) fn unread(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls().filter(|call| call.at == 0) {
        if !call.is(&[
            "basename", "chmod", "chown", "cp", "date", "dirname", "echo", "exit", "find", "kill",
            "ln", "ls", "mkdir", "mv", "printf", "pwd", "rm", "rmdir", "touch", "true", "false",
        ]) || call
            .args()
            .iter()
            .any(|arg| arg.is("-") || arg.is("/dev/stdin"))
        {
            continue;
        }
        for child in script.tree.children(call.stmt) {
            if let Some(Node::Redirect(redirect)) = script.tree.node(child)
                && redirect.fd.is_none()
                && matches!(
                    redirect.op,
                    Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc
                )
            {
                found.add(
                    2217,
                    whole(script, call),
                    format!("{} does not read its input", call.name),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn functions_need_no_word_of_their_own() {
        assert_eq!(places(2113, "sh", "function a { :; }"), ["1:1-1:18"]);
        assert_eq!(places(2112, "sh", "function a() { :; }"), ["1:1-1:20"]);
        assert_eq!(places(2111, "ksh", "function a() { :; }"), ["1:1-1:20"]);
        assert_eq!(places(2113, "bash", "function a { :; }"), [""; 0]);
    }

    #[test]
    fn a_program_name_is_not_its_output() {
        assert_eq!(places(2209, "bash", "a=date; b='date'; c=x"), ["1:1-1:2"]);
        assert_eq!(places(2209, "bash", "a=cat; $a b"), ["1:1-1:2"]);
        assert_eq!(places(2209, "bash", "a=cat b c"), ["1:1-1:10"]);
        assert_eq!(places(2209, "bash", "export a=cat; a+=cat"), [""; 0]);
    }

    #[test]
    fn commands_are_cut_in_two() {
        assert_eq!(places(2107, "bash", "[ a && b ]"), ["1:5-1:7"]);
        assert_eq!(places(2107, "bash", "[ a ] && [ b ]"), [""; 0]);
        assert_eq!(places(2215, "bash", "a\n--b c"), ["2:1-2:4"]);
        assert_eq!(places(2217, "bash", "echo < a; cat < a"), ["1:1-1:9"]);
    }
}
