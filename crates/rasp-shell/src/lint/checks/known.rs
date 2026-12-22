use super::super::tree::Id;
use super::super::words::unescape;
use super::commands::{Cmd, stmt_span};
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;

const KNOWN: &[&str] = &[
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

pub(super) fn known(word: &Word) -> Option<String> {
    let [WordPart::Lit(lit)] = word.parts.as_slice() else {
        return None;
    };
    Some(unescape(&lit.value, false)).filter(|text| KNOWN.contains(&text.as_str()))
}

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    let Node::Command(Command::Call(call)) = tree.node(cmd.id) else {
        return;
    };
    let [assign] = call.assigns.as_slice() else {
        return;
    };
    if assign.value.as_ref().and_then(known).is_none()
        || call
            .args
            .first()
            .is_some_and(|word| super::commands::leading(word).starts_with('-'))
    {
        return;
    }
    let redirected = tree
        .parent(cmd.id)
        .is_some_and(|id| matches!(tree.node(id), Node::Stmt(stmt) if !stmt.redirs.is_empty()));
    let span = if call.args.is_empty() && !redirected {
        let (start, stop) = tree.span(cmd.id);
        let text = tree.src.get(start..stop).unwrap_or_default();
        let name = text.find('=').and_then(|at| text.get(..at)).unwrap_or(text);
        (start, start + name.trim_end_matches('+').len())
    } else {
        stmt_span(tree, cmd.id)
    };
    lint.span(
        2209,
        Severity::Warning,
        span,
        "This stores the name of a command. Use `$(...)` for its output, or quote the name.",
    );
}

pub(super) fn redirect(lint: &mut Lint<'_, '_>, id: Id) {
    let Node::Redirect(redir) = lint.tree.node(id) else {
        return;
    };
    if !redir.is_hdoc()
        && redir.op != crate::token::Token::WordHdoc
        && known(&redir.word).is_some_and(|name| name != "file")
        && let Some((word, _)) = lint.tree.words(id).next()
    {
        lint.at(
            2238,
            Severity::Warning,
            word,
            "This redirects to a file with the name of a command. Use `|` or quote the name.",
        );
    }
}
