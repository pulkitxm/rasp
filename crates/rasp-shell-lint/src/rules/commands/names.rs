use rasp_shell::Token;
use rasp_shell::ast::{Command, WordPart};

use super::{name_end, whole};
use crate::dialect::Dialect;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};

pub(super) fn functions(script: &Script<'_>, found: &mut Found) {
    for (id, command) in script.commands() {
        let Command::Func(func) = command else {
            continue;
        };
        if !func.rsrv_word {
            continue;
        }
        let (code, message) = match (script.dialect, func.parens) {
            (Dialect::Sh | Dialect::Dash | Dialect::Busybox, true) => (
                2112,
                "sh does not know the word function, name() { ...; } is enough",
            ),
            (Dialect::Sh | Dialect::Dash | Dialect::Busybox, false) => (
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

pub(super) const PROGRAMS: &[&str] = &[
    "admin",
    "alias",
    "ar",
    "asa",
    "at",
    "awk",
    "basename",
    "batch",
    "bc",
    "bg",
    "break",
    "c99",
    "cal",
    "cat",
    "cd",
    "cflow",
    "chgrp",
    "chmod",
    "chown",
    "cksum",
    "cmp",
    "colon",
    "comm",
    "command",
    "compress",
    "continue",
    "cp",
    "crontab",
    "csplit",
    "ctags",
    "cut",
    "cxref",
    "date",
    "dd",
    "delta",
    "df",
    "diff",
    "dirname",
    "dot",
    "du",
    "echo",
    "ed",
    "env",
    "eval",
    "ex",
    "exec",
    "exit",
    "expand",
    "export",
    "expr",
    "fc",
    "fg",
    "file",
    "find",
    "fold",
    "fuser",
    "gencat",
    "get",
    "getconf",
    "getopts",
    "gettext",
    "grep",
    "hash",
    "head",
    "iconv",
    "ipcrm",
    "ipcs",
    "jobs",
    "join",
    "kill",
    "lex",
    "link",
    "ln",
    "locale",
    "localedef",
    "logger",
    "logname",
    "lp",
    "ls",
    "m4",
    "mailx",
    "make",
    "man",
    "mesg",
    "mkdir",
    "mkfifo",
    "more",
    "msgfmt",
    "mv",
    "newgrp",
    "ngettext",
    "nice",
    "nl",
    "nm",
    "nohup",
    "od",
    "paste",
    "patch",
    "pathchk",
    "pax",
    "pr",
    "printf",
    "prs",
    "ps",
    "pwd",
    "read",
    "readlink",
    "readonly",
    "realpath",
    "renice",
    "return",
    "rm",
    "rmdel",
    "rmdir",
    "sact",
    "sccs",
    "sed",
    "set",
    "sh",
    "shift",
    "sleep",
    "sort",
    "split",
    "strings",
    "strip",
    "stty",
    "tabs",
    "tail",
    "talk",
    "tee",
    "test",
    "time",
    "timeout",
    "times",
    "touch",
    "tput",
    "tr",
    "trap",
    "tsort",
    "tty",
    "type",
    "ulimit",
    "umask",
    "unalias",
    "uname",
    "uncompress",
    "unexpand",
    "unget",
    "uniq",
    "unlink",
    "unset",
    "uucp",
    "uudecode",
    "uuencode",
    "uustat",
    "uux",
    "val",
    "vi",
    "wait",
    "wc",
    "what",
    "who",
    "write",
    "xargs",
    "xgettext",
    "yacc",
    "zcat",
];

pub(super) fn values(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        if script.tree.role(id) != Role::Assign {
            continue;
        }
        let is_program = assign.value.as_ref().is_some_and(|value| {
            matches!(value.parts.as_slice(), [WordPart::Lit(lit)] if PROGRAMS.contains(&lit.value.as_str()))
        });
        let command = script.tree.parent(id);
        let started = command.and_then(|command| script.call(command));
        let is_alone = command.is_some_and(|command| {
            let assigns = script
                .tree
                .children(command)
                .filter(|child| script.tree.role(*child) == Role::Assign);
            assigns.count() == 1
        });
        let is_option = started.is_some_and(|call| call.at == 0 && call.name.starts_with('-'));
        if is_program && is_alone && !is_option {
            let (start, end) = script.span(id);
            let end = assign.index.as_ref().map_or_else(
                || name_end(assign).unwrap_or(end),
                |_| start + script.source(id).find("]=").unwrap_or_default() + 1,
            );
            found.add(
                2209,
                started.map_or((start, end), |call| whole(script, call)),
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

fn is_alternative(script: &Script<'_>, stmt: Id) -> bool {
    script.tree.role(stmt) == Role::Right
        && script.tree.parent(stmt).is_some_and(|around| {
            matches!(script.tree.node(around), Some(Node::Command(Command::Binary(binary))) if binary.op == Token::OrOr)
        })
}

pub(super) fn options_alone(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls().filter(|call| call.at == 0) {
        if let Some(name) = call.command()
            && !is_alternative(script, call.stmt)
            && name.word.is_some_and(|word| {
                matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('-'))
            })
        {
            if call.assigns.len() == 1 {
                found.add(
                    2037,
                    whole(script, call),
                    "this runs the option as a command, $(...) keeps what a command prints",
                );
                continue;
            }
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
        if !call.runs(&[
            "basename", "chgrp", "chmod", "chown", "cp", "echo", "kill", "ln", "ls", "mv",
            "printf", "pwd", "rm", "rmdir", "sleep", "touch",
        ]) {
            continue;
        }
        for child in script.tree.children(call.stmt) {
            if let Some(Node::Redirect(redirect)) = script.tree.node(child)
                && redirect.fd.as_ref().is_none_or(|fd| fd.value == "0")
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
        assert_eq!(
            places(
                2209,
                "bash",
                "export a=cat; a=cat b=c; a=cat b=c d; a=\"cat\""
            ),
            [""; 0]
        );
        assert_eq!(
            places(2209, "bash", "a+=cat; b[1]=cat"),
            ["1:1-1:2", "1:9-1:13"]
        );
    }

    #[test]
    fn commands_are_cut_in_two() {
        assert_eq!(places(2107, "bash", "[ a && b ]"), ["1:5-1:7"]);
        assert_eq!(places(2107, "bash", "[ a ] && [ b ]"), [""; 0]);
        assert_eq!(
            places(2215, "bash", "a\n--b c; a || -f b; a | \"-f\" b"),
            ["2:1-2:4"]
        );
        assert_eq!(places(2215, "bash", "a=b -c; a=b d=e -c"), ["1:17-1:19"]);
        assert_eq!(places(2037, "bash", "a=b -c; a=b d=e -c"), ["1:1-1:7"]);
        assert_eq!(places(2209, "bash", "a=ls -c"), [""; 0]);
        assert_eq!(
            places(2217, "bash", "echo < a; cat < a; true < a; date < a"),
            ["1:1-1:9"]
        );
    }
}
