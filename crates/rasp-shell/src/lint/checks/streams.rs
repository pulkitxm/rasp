use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::pipes::is_pipe;
use super::{Lint, Severity};
use crate::ast::{Command, Redirect, Stmt, SubstForm, WordPart};
use crate::token::Token;
use crate::walk::Node;

type Span = (usize, usize);

struct Target<'s> {
    redir: &'s Redirect,
    streams: Vec<String>,
    span: Span,
}

fn copies(redir: &Redirect) -> bool {
    match (redir.op, redir.word.parts.as_slice()) {
        (Token::DplIn, _) => true,
        (Token::DplOut, [WordPart::Lit(lit)]) => {
            lit.value.bytes().all(|c| c.is_ascii_digit() || c == b'-')
        }
        _ => false,
    }
}

fn feeds(tree: &Tree<'_>, stmt: Id, input: bool) -> bool {
    tree.within(stmt).any(|id| match tree.node(id) {
        Node::Part(WordPart::Cmd(_)) => input,
        Node::Part(WordPart::Proc(process)) => (process.op == Token::CmdIn) == input,
        _ => false,
    })
}

fn mark(redir: &Redirect) -> Span {
    let start = redir.op_pos.offset() as usize;
    match redir.op {
        Token::Hdoc | Token::DashHdoc => (
            redir.word.pos().offset() as usize,
            redir.word.end().offset() as usize,
        ),
        Token::RdrAll | Token::RdrAllClob | Token::AppAll | Token::AppAllClob => {
            (start + 1, start + redir.op.text().len())
        }
        op => (start, start + op.text().len()),
    }
}

fn outside(stmt: &Stmt) -> Vec<&Redirect> {
    let test = match &stmt.cmd {
        Some(Command::Call(call)) => call
            .args
            .first()
            .is_some_and(|word| literal(word).as_deref() == Some("["))
            .then(|| call.args.last())
            .flatten()
            .map_or(0, |word| word.pos().offset()),
        _ => 0,
    };
    stmt.redirs
        .iter()
        .filter(|redir| redir.op_pos.offset() >= test)
        .collect()
}

fn streams(redir: &Redirect) -> Vec<String> {
    let default: &[&str] = match redir.op {
        Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc | Token::DplIn => &["0"],
        Token::RdrAll | Token::RdrAllClob | Token::AppAll | Token::AppAllClob | Token::DplOut => {
            &["1", "2"]
        }
        _ => &["1"],
    };
    let fd = redir.fd.as_ref().filter(|fd| fd.value != "&");
    let default = if redir.fd.is_some() {
        &["1", "2"]
    } else {
        default
    };
    fd.map_or_else(
        || default.iter().map(|&name| name.to_owned()).collect(),
        |fd| vec![fd.value.clone()],
    )
}

fn targets<'s>(redirs: &[&'s Redirect]) -> Vec<Target<'s>> {
    let unclear = redirs.iter().any(|redir| {
        copies(redir)
            || redir.op == Token::RdrInOut
            || redir
                .fd
                .as_ref()
                .is_some_and(|fd| fd.value.starts_with('{'))
    });
    if unclear {
        return Vec::new();
    }
    redirs
        .iter()
        .map(|redir| Target {
            redir,
            streams: streams(redir),
            span: mark(redir),
        })
        .collect()
}

pub(super) fn repeated(lint: &mut Lint<'_, '_>, stmt: &Stmt) {
    if stmt.redirs.len() < 2 {
        return;
    }
    let found = targets(&outside(stmt));
    let mut names: Vec<&String> = found.iter().flat_map(|target| &target.streams).collect();
    names.sort_unstable();
    for target in &found {
        let shared = target.streams.iter().any(|name| {
            let first = names.partition_point(|other| *other < name);
            names.get(first + 1) == Some(&name)
        });
        if shared {
            lint.span(
                2261,
                Severity::Error,
                target.span,
                "Another redirect of this command uses the same stream, and only the last one counts.",
            );
        }
    }
}

fn last_of(stmt: &Stmt, stream: &str, input: bool) -> Option<Span> {
    let stmt = match &stmt.cmd {
        Some(Command::Func(func)) if stmt.redirs.is_empty() => &func.body,
        _ => stmt,
    };
    let found: Vec<Target<'_>> = targets(&outside(stmt))
        .into_iter()
        .filter(|target| {
            let reads = matches!(
                target.redir.op,
                Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc
            );
            let both = target.redir.fd.as_ref().is_some_and(|fd| fd.value == "&");
            (reads && !both) == input && target.streams.iter().any(|name| name == stream)
        })
        .collect();
    found.last().map(|target| target.span)
}

pub(super) fn piped(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let op = match tree.node(id) {
        Node::Command(cmd @ Command::Binary(binary)) if is_pipe(cmd) => binary.op,
        _ => return,
    };
    let before = tree
        .children(id + 1)
        .find(|id| matches!(tree.node(*id), Node::Command(cmd) if is_pipe(cmd)))
        .map_or(id + 1, |id| tree.after(id + 1));
    let after = tree.after(id + 1);
    if let Node::Stmt(stmt) = tree.node(before)
        && op == Token::Or
        && !tree.follows(before)
        && !matches!(stmt.cmd, Some(Command::Time(_)))
        && let Some(span) = last_of(stmt, "1", false)
        && !feeds(tree, before, false)
    {
        lint.span(
            2260,
            Severity::Error,
            span,
            "This redirect takes the output, so the pipe gets nothing. Use `tee` for both.",
        );
    }
    if let Node::Stmt(stmt) = tree.node(after)
        && !tree.follows(after)
        && let Some(span) = last_of(stmt, "0", true)
        && !feeds(tree, after, true)
    {
        lint.span(
            2259,
            Severity::Error,
            span,
            "This redirect replaces the input that the pipe gives.",
        );
    }
}

pub(super) fn captured(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Part(WordPart::Cmd(subst)) = tree.node(id) else {
        return;
    };
    let ([stmt], SubstForm::Parens | SubstForm::Backquotes) = (subst.stmts.as_slice(), subst.form)
    else {
        return;
    };
    let mut last = stmt;
    while let Some(Command::Binary(binary)) = &last.cmd
        && matches!(binary.op, Token::Or | Token::OrAnd)
        && last.redirs.is_empty()
        && !last.negated
        && !last.background
    {
        last = &binary.y;
    }
    let joined = matches!(&last.cmd, Some(Command::Binary(_) | Command::Time(_)));
    if last.negated || stmt.background || joined {
        return;
    }
    let Some(redir) = lost(last) else {
        return;
    };
    lint.at(
        2327,
        Severity::Warning,
        id,
        "The output goes elsewhere, so this substitution is empty.",
    );
    lint.span(
        2328,
        Severity::Error,
        whole(tree, redir),
        "This redirect takes the output that the substitution reads.",
    );
}

pub(super) fn whole(tree: &Tree<'_>, redir: &Redirect) -> Span {
    let start = redir.pos().offset() as usize;
    let stop = redir.word.end().offset() as usize;
    (start, super::commands::joined(tree, stop))
}

fn lost(stmt: &Stmt) -> Option<&Redirect> {
    let stmt = match &stmt.cmd {
        Some(Command::Func(func)) if stmt.redirs.is_empty() => &func.body,
        _ => stmt,
    };
    for redir in outside(stmt) {
        let own = redir.fd.as_ref().is_none_or(|fd| fd.value == "1");
        match redir.op {
            Token::DplIn | Token::DplOut if literal(&redir.word).as_deref() == Some("1") => {
                return None;
            }
            Token::RdrOut | Token::AppOut if own => return Some(redir),
            Token::DplOut if copies(redir) && redir.fd.is_none() => return Some(redir),
            _ => {}
        }
    }
    None
}
