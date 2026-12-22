use std::collections::BTreeSet;

use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Cmd, flagged, stmt_span};
use super::{Lint, Severity};
use crate::ast::{Command, Stmt, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut loops = Vec::new();
    let mut takers = BTreeSet::new();
    for id in 0..tree.len() {
        if !reads_lines(tree, id) {
            continue;
        }
        let mut found = Vec::new();
        list(tree, id, "do", &mut found);
        if !found.is_empty() {
            loops.push(id);
            takers.extend(found);
        }
    }
    for id in loops {
        let (start, stop) = tree.span(id);
        lint.span(
            2095,
            Severity::Info,
            (start, blank_end(tree, stop)),
            "A command in this loop takes the lines that `read` waits for.",
        );
    }
    for id in takers {
        let cmd = Cmd::new(tree, id);
        let span = stmt_span(tree, id);
        let word = cmd.word(tree).1;
        let depth = lint.depth(id);
        let fix = option(&cmd).map_or_else(
            || Edit::tail(span.1, 0, " < /dev/null", depth),
            |option| Edit::tail(word, 0, option, depth + 1),
        );
        lint.fixable(
            2095,
            Severity::Warning,
            span,
            "This command reads the input of the loop. Add `< /dev/null`.",
            vec![fix],
        );
    }
}

pub(super) fn blank_end(tree: &Tree<'_>, stop: usize) -> usize {
    let rest = tree.src.get(stop..).unwrap_or_default();
    let mut after = rest;
    while let Some(next) = after
        .strip_prefix([' ', '\t'])
        .or_else(|| after.strip_prefix("\\\n"))
    {
        after = next;
    }
    let comment = if after.starts_with('#') && after.len() < rest.len() {
        after.split('\n').next().map_or(0, str::len)
    } else {
        0
    };
    stop + rest.len() - after.len() + comment
}

fn takes_input(stmt: &Stmt) -> bool {
    stmt.redirs.iter().any(|redir| {
        matches!(
            redir.op,
            Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc | Token::DplIn
        ) && redir.fd.as_ref().is_none_or(|fd| fd.value == "0")
    })
}

fn reads_lines(tree: &Tree<'_>, id: Id) -> bool {
    let Node::Command(Command::While(cmd)) = tree.node(id) else {
        return false;
    };
    let [cond] = cmd.cond.as_slice() else {
        return false;
    };
    let Some(Command::Call(call)) = &cond.cmd else {
        return false;
    };
    let mut words = call.args.iter().map(literal);
    !cmd.until
        && !cond.negated
        && !takes_input(cond)
        && words.next().flatten().as_deref() == Some("read")
        && !words.any(|word| word.as_deref() == Some("-u"))
}

fn list(tree: &Tree<'_>, id: Id, wanted: &str, found: &mut Vec<Id>) {
    for child in tree.children(id) {
        if matches!(tree.node(child), Node::List(name) if name == wanted) {
            stmts(tree, child, found);
        }
    }
}

fn stmts(tree: &Tree<'_>, id: Id, found: &mut Vec<Id>) {
    for child in tree.children(id) {
        if let Node::Stmt(node) = tree.node(child) {
            stmt(tree, child, node, found);
        }
    }
}

fn stmt(tree: &Tree<'_>, id: Id, node: &Stmt, found: &mut Vec<Id>) {
    let Some(command) = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::Command(_)))
    else {
        return;
    };
    let given = takes_input(node);
    let Node::Command(cmd) = tree.node(command) else {
        return;
    };
    if node.negated {
        return;
    }
    match cmd {
        Command::Call(_) => {
            let cmd = Cmd::new(tree, command);
            if !given && greedy(&cmd) {
                found.push(command);
            }
            if !cmd.is("[") {
                substitutions(tree, command, found);
            }
        }
        Command::Decl(_) => substitutions(tree, command, found),
        _ if given => {}
        Command::If(_) => branch(tree, command, found),
        Command::While(_) => {
            list(tree, command, "cond", found);
            list(tree, command, "do", found);
        }
        Command::For(_) => list(tree, command, "do", found),
        Command::Block(_) => list(tree, command, "block", found),
        Command::Subshell(_) => list(tree, command, "subshell", found),
        Command::Binary(binary) if matches!(binary.op, Token::Or | Token::OrAnd) => {
            stmt(tree, command + 1, &binary.x, found);
        }
        _ => {}
    }
}

fn branch(tree: &Tree<'_>, id: Id, found: &mut Vec<Id>) {
    list(tree, id, "cond", found);
    list(tree, id, "then", found);
    for child in tree.children(id) {
        if matches!(tree.node(child), Node::List("else")) {
            branch(tree, child, found);
        }
    }
}

fn substitutions(tree: &Tree<'_>, id: Id, found: &mut Vec<Id>) {
    for child in tree.children(id) {
        match tree.node(child) {
            Node::Part(WordPart::Cmd(_)) => list(tree, child, "list", found),
            Node::Word(_) | Node::Assign(_) | Node::Part(WordPart::Double(_)) => {
                substitutions(tree, child, found);
            }
            _ => {}
        }
    }
}

fn option(cmd: &Cmd<'_>) -> Option<&'static str> {
    match cmd.name.as_deref()?.rsplit('/').next()? {
        "ssh" => Some(" -n"),
        "ffmpeg" => Some(" -nostdin"),
        "mplayer" => Some(" -noconsolecontrols"),
        _ => None,
    }
}

fn greedy(cmd: &Cmd<'_>) -> bool {
    let has = |flag: &str| {
        cmd.args()
            .iter()
            .any(|(_, word)| literal(word).as_deref() == Some(flag))
    };
    match cmd.name.as_deref().and_then(|name| name.rsplit('/').next()) {
        Some("ssh") => !flagged(cmd.args(), &["n"]),
        Some("ffmpeg") => !has("-nostdin"),
        Some("mplayer") => !has("-noconsolecontrols"),
        Some("HandBrakeCLI") => true,
        _ => false,
    }
}
