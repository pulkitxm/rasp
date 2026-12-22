use super::super::shell::Shell;
use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Arg, Cmd, flagged, stmt_span};
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const LISTED: &[&str] = &[
    "o",
    "l",
    "L",
    "r",
    "R",
    "A",
    "B",
    "only-matching",
    "files-with-matches",
    "recursive",
    "after-context",
    "before-context",
];

const fn is_pipe(cmd: &Command) -> bool {
    matches!(cmd, Command::Binary(binary) if matches!(binary.op, Token::Or | Token::OrAnd))
}

fn stages(tree: &Tree<'_>, id: Id, found: &mut Vec<Id>) {
    for stmt in tree.children(id) {
        let inner = tree
            .children(stmt)
            .find(|id| matches!(tree.node(*id), Node::Command(cmd) if is_pipe(cmd)));
        match (inner, tree.node(stmt)) {
            (Some(inner), Node::Stmt(node)) if node.redirs.is_empty() && !node.negated => {
                stages(tree, inner, found);
            }
            _ => found.push(stmt),
        }
    }
}

pub(super) fn pipeline(tree: &Tree<'_>, id: Id) -> Option<Vec<Id>> {
    let Node::Command(cmd) = tree.node(id) else {
        return None;
    };
    let nested = tree
        .parent(id)
        .and_then(|id| tree.parent(id))
        .is_some_and(|id| matches!(tree.node(id), Node::Command(cmd) if is_pipe(cmd)));
    if !is_pipe(cmd) || nested {
        return None;
    }
    let mut found = Vec::new();
    stages(tree, id, &mut found);
    Some(found)
}

pub(super) fn call_of<'a>(tree: &Tree<'a>, stmt: Id) -> Option<Cmd<'a>> {
    tree.children(stmt)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Call(_))))
        .map(|id| Cmd::new(tree, id))
}

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id, pipefail: Option<bool>) {
    let tree = lint.tree;
    let Some(stages) = pipeline(tree, id) else {
        return;
    };
    let calls: Vec<Option<Cmd<'_>>> = stages.iter().map(|id| call_of(tree, *id)).collect();
    for call in calls.iter().skip(1).flatten() {
        if let Some(exits) = pipefail
            && matches!(call.base().as_deref(), Some("grep" | "egrep" | "fgrep"))
            && (flagged(call.rest(), &["q", "quiet"])
                || (exits && flagged(call.rest(), &["m", "max-count"])))
        {
            lint.span(
                2337,
                Severity::Warning,
                stmt_span(tree, call.id),
                "`grep -q` stops early, and with `pipefail` the pipeline then fails. Drop `-q` and send the output to `/dev/null`.",
            );
        }
    }
    for pair in calls.windows(2) {
        if let [Some(left), next] = pair {
            pair_of(lint, left, next.as_ref());
        }
    }
    if let [Some(left), Some(right)] = calls.as_slice() {
        replaced(lint, left, right);
    }
}

fn pair_of(lint: &mut Lint<'_, '_>, left: &Cmd<'_>, right: Option<&Cmd<'_>>) {
    let tree = lint.tree;
    let next = right.and_then(Cmd::first);
    let whole = stmt_span(tree, left.id);
    let word = left.word(tree);
    let args = left.rest();
    let after = right.map_or(&[][..], Cmd::rest);
    let (code, severity, span, message) = match (left.first().as_deref(), next.as_deref()) {
        (Some("ls"), Some("grep")) => (
            2010,
            Severity::Warning,
            word,
            "Use a pattern or a loop with a test in place of `ls | grep`.",
        ),
        (Some("ls"), Some("xargs")) => (
            2011,
            Severity::Warning,
            word,
            "Use `find ... -exec` or `find -print0 | xargs -0`. File names can hold spaces and newlines.",
        ),
        (Some("ls"), _) => (
            2012,
            Severity::Info,
            whole,
            "Use `find` in place of `ls`. File names can hold spaces and newlines.",
        ),
        (Some("ps"), Some("grep")) if !flagged(args, &["p", "pid"]) => (
            2009,
            Severity::Info,
            whole,
            "Use `pgrep` to search for processes.",
        ),
        (Some("find"), Some("xargs"))
            if !flagged(after, &["0", "null"])
                && !args.iter().any(|(_, word)| {
                    literal(word)
                        .is_some_and(|text| text.contains("print0") || text.contains("printf"))
                }) =>
        {
            (
                2038,
                Severity::Warning,
                whole,
                "Use `-print0 | xargs -0` or `-exec`. File names can hold spaces and newlines.",
            )
        }
        (Some("grep"), Some("wc")) if !flagged(args, LISTED) && counts_lines(after) => (
            2126,
            Severity::Style,
            whole,
            "Use `grep -c` to count lines.",
        ),
        _ => return,
    };
    lint.span(code, severity, span, message);
}

fn counts_lines(args: &[Arg<'_>]) -> bool {
    let flags = super::commands::flags(args);
    !flags.is_empty()
        && flags
            .iter()
            .all(|(_, flag)| matches!(flag.as_str(), "l" | "lines"))
}

const fn expansion(word: &Word) -> bool {
    let part = match word.parts.as_slice() {
        [WordPart::Double(double)] => double.parts.as_slice(),
        parts => parts,
    };
    matches!(
        part,
        [WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)]
    )
}

fn replaced(lint: &mut Lint<'_, '_>, left: &Cmd<'_>, right: &Cmd<'_>) {
    if let (Some("echo"), [(_, word)]) = (left.first().as_deref(), left.rest())
        && expansion(word)
        && substitutes(lint.shell, right)
    {
        let stop = stmt_span(lint.tree, right.id).1;
        let rest = lint.tree.src.get(stop..).unwrap_or_default();
        let mut after = rest;
        while let Some(next) = after
            .strip_prefix([' ', '\t'])
            .or_else(|| after.strip_prefix("\\\n"))
        {
            after = next;
        }
        let span = (
            stmt_span(lint.tree, left.id).0,
            stop + rest.len() - after.len(),
        );
        report_sed(lint, span);
    }
}

fn report_sed(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2001,
        Severity::Style,
        span,
        "Use `${variable//search/replacement}` in place of `sed`.",
    );
}

pub(super) fn from_string(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    let fed = tree.parent(cmd.id).is_some_and(|id| {
        matches!(tree.node(id), Node::Stmt(stmt) if stmt
            .redirs
            .iter()
            .any(|redir| redir.op == Token::WordHdoc))
    });
    if fed && substitutes(lint.shell, cmd) {
        let span = stmt_span(tree, cmd.id);
        report_sed(lint, span);
    }
}

fn substitutes(shell: Shell, cmd: &Cmd<'_>) -> bool {
    if !matches!(shell, Shell::Bash | Shell::Ksh) || cmd.first().as_deref() != Some("sed") {
        return false;
    }
    let script = match cmd.rest() {
        [(_, script)] => script,
        [(_, flag), (_, script)] if literal(flag).as_deref() == Some("-e") => script,
        _ => return false,
    };
    let text = visible(&script.parts);
    let mut chars = text.chars();
    chars.next() == Some('s')
        && chars
            .next()
            .is_some_and(|mark| chars.filter(|c| *c == mark).count() == 2)
}

fn visible(parts: &[WordPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            WordPart::Double(double) => visible(&double.parts),
            part => super::super::words::part_literal(part, false)
                .unwrap_or_else(|| "\u{fffd}".to_owned()),
        })
        .collect()
}
