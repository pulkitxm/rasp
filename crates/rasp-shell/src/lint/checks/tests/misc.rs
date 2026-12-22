use super::compare::{blank_end, never_equal};
use super::cond::{UNARY_OPS, constant, is_known_binary, source};
use super::{Lint, Severity};
use crate::ast::{CaseClause, Command, FuncDecl, Stmt, Subshell, SubstForm, WordPart};
use crate::lint::fix::Edit;
use crate::lint::shell::Shell;
use crate::lint::tree::Id;
use crate::token::Token;
use crate::walk::Node;

const COMPOUND: &str =
    "`time` only works with simple commands in this shell. Start `sh -c` with it.";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(cmd) => command(lint, id, cmd),
            Node::Part(WordPart::Cmd(part))
                if matches!(part.form, SubstForm::TempFile | SubstForm::ReplyVar)
                    && !matches!(lint.shell, Shell::Bash | Shell::Ksh) =>
            {
                lint.at(
                    2127,
                    Severity::Error,
                    id,
                    "Only bash 5.3 and ksh run commands this way.",
                );
            }
            _ => {}
        }
    }
}

fn command(lint: &mut Lint<'_, '_>, id: Id, cmd: &Command) {
    match cmd {
        Command::Subshell(cmd) => subshell(lint, id, cmd),
        Command::Func(cmd) => function(lint, id, cmd),
        Command::Case(cmd) => case(lint, id, cmd),
        Command::Time(cmd) if matches!(lint.shell, Shell::Sh | Shell::Dash | Shell::Busybox) => {
            if let Some(stmt) = &cmd.stmt {
                timed(lint, cmd.time.offset() as usize, stmt);
            }
        }
        Command::Binary(cmd) if matches!(cmd.op, Token::Or | Token::OrAnd) => {
            pipeline(lint, id);
        }
        Command::TestDecl(cmd) => {
            if let Some(Command::Block(block)) = &cmd.body.cmd {
                negated(lint, id, &block.stmts);
            }
        }
        _ => {}
    }
}

fn subshell(lint: &mut Lint<'_, '_>, id: Id, cmd: &Subshell) {
    let [stmt] = cmd.stmts.as_slice() else {
        return;
    };
    let mut stmt = stmt;
    let call = loop {
        if stmt.background {
            return;
        }
        match &stmt.cmd {
            Some(Command::Binary(cmd)) if matches!(cmd.op, Token::AndAnd | Token::OrOr) => {
                stmt = &cmd.x;
            }
            Some(Command::Call(call)) if call.assigns.is_empty() => break call,
            _ => return,
        }
    };
    let [first, second, ..] = call.args.as_slice() else {
        return;
    };
    let unary = constant(first).is_some_and(|text| {
        text.strip_prefix('-')
            .is_some_and(|letter| letter.len() == 1 && UNARY_OPS.contains(letter))
    });
    if unary {
        lint.at(
            2204,
            Severity::Error,
            id,
            "This runs a command in a subshell. Use `[ ]` for a test.",
        );
    } else if constant(second).is_some_and(|text| is_known_binary(&text)) {
        lint.at(
            2205,
            Severity::Warning,
            id,
            "This runs a command in a subshell. Use `[ ]` for a test.",
        );
    }
}

fn function(lint: &mut Lint<'_, '_>, id: Id, cmd: &FuncDecl) {
    if !cmd.rsrv_word {
        return;
    }
    let (code, severity, message) = match (lint.shell, cmd.parens) {
        (Shell::Bash, _) | (Shell::Ksh, false) => return,
        (Shell::Ksh, true) => (
            2111,
            Severity::Error,
            "ksh does not accept `function` together with `()`. Use one of them.",
        ),
        (_, true) => (
            2112,
            Severity::Warning,
            "`function` is not a standard word. Remove it.",
        ),
        (_, false) => (
            2113,
            Severity::Warning,
            "`function` is not a standard word. Write `name()` instead.",
        ),
    };
    let start = lint.tree.span(id).0;
    let mut body = &cmd.body;
    while let Some(Command::Binary(pipe)) = &body.cmd {
        body = &pipe.x;
    }
    let stop = body
        .cmd
        .as_ref()
        .map_or(start, |body| body.end().offset() as usize);
    let stop = blank_end(lint.tree.src, stop);
    lint.span(code, severity, (start, stop), message);
}

fn case(lint: &mut Lint<'_, '_>, id: Id, cmd: &CaseClause) {
    let falls = cmd.items.iter().any(|item| match item.op {
        Token::SemiAnd => !matches!(lint.shell, Shell::Bash | Shell::Ksh),
        Token::DblSemiAnd => lint.shell != Shell::Bash,
        _ => false,
    });
    if falls {
        lint.at(
            2127,
            Severity::Error,
            id,
            "This shell has no `;&` or `;;&` in a `case`.",
        );
    }
    let tree = lint.tree;
    let mut children = tree.children(id);
    let Some(word) = children.next() else {
        return;
    };
    if constant(&cmd.word).is_some() {
        lint.at(
            2194,
            Severity::Warning,
            word,
            "This word never changes. A `$` may be missing.",
        );
        return;
    }
    for item in children.filter(|id| matches!(tree.node(*id), Node::CaseItem(_))) {
        for (id, pattern) in tree.words(item) {
            if never_equal(&cmd.word, pattern) {
                lint.at(
                    2195,
                    Severity::Warning,
                    id,
                    "This pattern can never match the word of the `case`.",
                );
            }
        }
    }
}

const fn is_simple(cmd: &Command) -> bool {
    matches!(cmd, Command::Call(_) | Command::Decl(_) | Command::Let(_))
}

fn timed(lint: &mut Lint<'_, '_>, start: usize, stmt: &Stmt) {
    let mut first = stmt;
    let mut pipe = false;
    while let Some(Command::Binary(cmd)) = &first.cmd {
        pipe = pipe || matches!(cmd.op, Token::Or | Token::OrAnd);
        first = &cmd.x;
    }
    if pipe {
        lint.span(
            2176,
            Severity::Warning,
            (start, start + 4),
            "`time` is not defined for a pipeline in this shell. Time one command, or use bash.",
        );
    }
    if first.cmd.as_ref().is_some_and(|cmd| !is_simple(cmd)) {
        let stop = blank_end(lint.tree.src, stmt.end().offset() as usize);
        let span = (stmt.position.offset() as usize, stop);
        lint.span(2177, Severity::Warning, span, COMPOUND);
    }
}

fn pipeline(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let mut children = tree.children(id);
    if let (Some(left), Some(right)) = (children.next(), children.next()) {
        for id in [left, right] {
            let empty = matches!(tree.node(id), Node::Stmt(stmt) if stmt.cmd.is_none());
            let redirect = tree
                .children(id)
                .find(|id| matches!(tree.node(*id), Node::Redirect(_)));
            if empty && let Some(redirect) = redirect {
                lint.at(
                    2189,
                    Severity::Error,
                    redirect,
                    "This part of the pipeline has no command, only a redirection.",
                );
            }
        }
        if lint.shell != Shell::Bash && lint.shell != Shell::Ksh {
            let first = tree
                .children(left)
                .find(|id| matches!(tree.node(*id), Node::Command(Command::Call(_))))
                .and_then(|id| tree.words(id).next());
            if let Some((id, word)) = first
                && constant(word).is_some_and(|text| text == "time")
            {
                let start = tree.span(id).0 + usize::from(source(tree, id).starts_with('\\'));
                lint.span(
                    2176,
                    Severity::Warning,
                    (start, tree.span(id).1),
                    "`time` is not defined for a pipeline in this shell. Time one command, or use bash.",
                );
            }
        }
    }
}

fn negated(lint: &mut Lint<'_, '_>, id: Id, stmts: &[Stmt]) {
    let tree = lint.tree;
    let block = tree
        .within(id)
        .find(|id| matches!(tree.node(*id), Node::List("block")))
        .unwrap_or(id);
    let ids = tree
        .children(block)
        .filter(|id| matches!(tree.node(*id), Node::Stmt(_)));
    for ((at, stmt), id) in stmts.iter().enumerate().zip(ids) {
        if !stmt.negated || stmt.background {
            continue;
        }
        let test = match &stmt.cmd {
            Some(Command::Test(_)) => true,
            Some(Command::Call(call)) => call
                .args
                .first()
                .is_some_and(|word| word.lit().as_deref() == Some("[")),
            _ => false,
        };
        let severity = if at + 1 == stmts.len() {
            Severity::Style
        } else {
            Severity::Error
        };
        let start = stmt.position.offset() as usize;
        if test {
            lint.span(
                2315,
                severity,
                (start, start + 1),
                "A failing `!` does not stop a bats test. Put the `!` inside the brackets.",
            );
        } else {
            let fix = vec![Edit::head(start, 0, "run ", lint.mark(id))];
            lint.fixable(
                2314,
                severity,
                (start, start + 1),
                "A failing `!` does not stop a bats test. Use `run ! command`.",
                fix,
            );
        }
    }
}
