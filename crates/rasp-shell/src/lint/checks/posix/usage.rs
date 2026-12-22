use super::super::super::shell::Shell;
use super::super::super::tree::Id;
use super::super::super::words::{brace_spans, sole_part};
use super::super::commands::globs;
use super::super::expand::concat::holds_array;
use super::super::tests::arith::let_stop;
use super::super::{Lint, Severity};
use super::commands::{base_name, let_span};
use super::{Arg, Simple, UNKNOWN, loops, printf};
use crate::ast::{ArithmExpr, Command, Loop, Stmt, Word, WordPart};
use crate::lint::fix::Edit;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let pipes_stay = loops::pipes_stay(lint);
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Stmt(stmt) => {
                if let Some(simple) = Simple::new(stmt, tree.src) {
                    command(lint, id, stmt, &simple);
                    if matches!(simple.effective(), Some("break" | "continue")) {
                        loops::check(lint, id, &simple, pipes_stay);
                    }
                }
                if let Some(Command::Let(cmd)) = &stmt.cmd {
                    let mut span = let_span(stmt, cmd, tree.src).0;
                    let end = cmd
                        .exprs
                        .last()
                        .map_or(0, |expr| expr.end().offset() as usize);
                    if span.1 <= end {
                        span.1 = match cmd.exprs.last() {
                            Some(ArithmExpr::Word(word)) => let_stop(tree.src, word).unwrap_or(end),
                            _ => end,
                        };
                    }
                    arithmetic(lint, span);
                }
            }
            Node::Command(Command::For(cmd)) => {
                if let Loop::Words(iter) = &cmd.header
                    && !cmd.select
                {
                    loop_words(lint, id, &iter.items);
                }
            }
            Node::Part(WordPart::Double(double)) if double.dollar => {
                let first = double.parts.first();
                if matches!(first, Some(WordPart::Lit(lit)) if lit.value.starts_with(['(', '{'])) {
                    let text = tree.text(tree.span(id));
                    let close = if text.starts_with("$\"{") { '}' } else { ')' };
                    let fix = if text.contains(close) {
                        vec![Edit::head(tree.span(id).0, 2, "\"$", lint.depth(id))]
                    } else {
                        Vec::new()
                    };
                    lint.fixable(2247, Severity::Warning, lint.tree.span(id),
                        "`$\"` marks text to translate. Put the `$` inside the quotes to expand it.", fix);
                }
            }
            _ => {}
        }
    }
}

const DECLARES: &[&str] = &["declare", "export", "let", "local", "readonly", "typeset"];

fn arithmetic(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    if matches!(lint.shell, Shell::Bash | Shell::Ksh) {
        lint.span(
            2219,
            Severity::Style,
            span,
            "Write `(( .. ))` in place of `let`.",
        );
    }
}

fn command(lint: &mut Lint<'_, '_>, id: Id, stmt: &Stmt, simple: &Simple) {
    let direct = simple.name() != Some("builtin");
    let skip = usize::from(!direct);
    let Some((first, args)) = simple.words.get(skip..).and_then(<[Arg]>::split_first) else {
        return;
    };
    let words: &[Word] = match &stmt.cmd {
        Some(Command::Call(call)) => call.args.get(skip + 1..).unwrap_or_default(),
        _ => &[],
    };
    let Some(name) = first.text.as_deref() else {
        return;
    };
    match name {
        "exit" => status(lint, args, true),
        "return" => status(lint, args, false),
        "let" if direct => arithmetic(lint, simple.span()),
        "printf" => printf::check(lint, args, words),
        "alias" => aliases(lint, args),
        "." if matches!(lint.shell, Shell::Sh | Shell::Dash) => {
            if let Some(second) = args.get(1) {
                lint.span(
                    2240,
                    Severity::Warning,
                    second.span(),
                    "This shell gives a sourced file no arguments. Use `set --` first.",
                );
            }
        }
        "local" => local(lint, id, first),
        _ if base_name(name) == "chmod" => {
            for arg in args {
                if arg.text.as_deref() == Some("-r") {
                    lint.span(
                        2253,
                        Severity::Warning,
                        arg.span(),
                        "`-r` takes the read permission away. Write `-R` for all files below, or `a-r`.",
                    );
                }
            }
        }
        _ => {}
    }
    if name == "export" {
        exported(lint, stmt, words);
    }
    if name != "let" && DECLARES.contains(&name) {
        keywords(lint, args);
    }
}

fn aliases(lint: &mut Lint<'_, '_>, args: &[Arg]) {
    for arg in args {
        let reads = |rest: &str| {
            rest.strip_prefix('{')
                .unwrap_or(rest)
                .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '@' | '*'))
        };
        if arg.shape.contains('=') && arg.shape.split('$').skip(1).any(reads) {
            lint.span(
                2142,
                Severity::Error,
                arg.span(),
                "An alias gets no arguments. Write a function.",
            );
        }
    }
}

fn exported(lint: &mut Lint<'_, '_>, stmt: &Stmt, words: &[Word]) {
    let naked: Vec<&Word> = match &stmt.cmd {
        Some(Command::Decl(decl)) => decl
            .args
            .iter()
            .filter(|assign| assign.name.is_none())
            .filter_map(|assign| assign.value.as_ref())
            .collect(),
        _ => words.iter().collect(),
    };
    for word in naked {
        let part = sole_part(word);
        let (start, stop) = (word.pos().offset() as usize, word.end().offset() as usize);
        let continued = lint.tree.joined(stop) > stop;
        if !continued && matches!(part, Some(WordPart::Param(param)) if param.simple()) {
            lint.span(
                2163,
                Severity::Warning,
                (start, stop),
                "This exports the variable that the value names. Leave the `$` out.",
            );
        }
    }
}

fn keywords(lint: &mut Lint<'_, '_>, args: &[Arg]) {
    let src = lint.tree.src;
    for arg in args {
        let raw = src.get(arg.start..arg.stop).unwrap_or_default();
        let rest = src.get(arg.stop..).unwrap_or_default();
        if DECLARES.contains(&raw.trim_start_matches('\\')) && !rest.starts_with(['=', '+', '[']) {
            lint.span(
                2316,
                Severity::Error,
                arg.span(),
                "This is taken as a variable name, not as a command.",
            );
        }
    }
}

fn status(lint: &mut Lint<'_, '_>, args: &[Arg], exit: bool) {
    let Some(first) = args.first() else {
        return;
    };
    let span = first.span();
    if args.len() > 1 {
        lint.span(
            if exit { 2241 } else { 2151 },
            Severity::Error,
            span,
            "The status is one number. Print other values instead.",
        );
        return;
    }
    let text = first.shape.replace(UNKNOWN, "");
    if text.is_empty() {
        return;
    }
    let digits = text
        .strip_prefix('-')
        .filter(|_| first.shape.starts_with('-'));
    if !digits
        .unwrap_or(&text)
        .bytes()
        .all(|byte| byte.is_ascii_digit())
    {
        lint.span(
            if exit { 2242 } else { 2152 },
            Severity::Error,
            span,
            "The status is a number from 0 to 255. Print other values instead.",
        );
        return;
    }
    let negative = digits.is_some();
    let number = text.trim_start_matches('0');
    if !negative && (number.len() < 3 || number.len() == 3 && number <= "255") {
        return;
    }
    let (code, severity) = match (lint.shell, exit) {
        (Shell::Sh, _) => (3426, Severity::Error),
        (Shell::Dash | Shell::Busybox, _) if negative => (2339, Severity::Error),
        (_, true) => (2340, Severity::Warning),
        (Shell::Bash | Shell::Busybox, false) => (2341, Severity::Warning),
        _ => return,
    };
    lint.span(
        code,
        severity,
        span,
        "The status is outside of 0 to 255, so another number arrives.",
    );
}

fn local(lint: &mut Lint<'_, '_>, id: Id, word: &Arg) {
    if !matches!(lint.shell, Shell::Bash | Shell::Dash | Shell::Busybox) || in_function(lint, id) {
        return;
    }
    let (start, stop) = word.span();
    let escaped = lint
        .tree
        .src
        .get(start..stop)
        .is_some_and(|text| text.starts_with('\\'));
    lint.span(
        2168,
        Severity::Error,
        (start + usize::from(escaped), stop),
        "`local` works in functions only.",
    );
}

fn in_function(lint: &Lint<'_, '_>, id: Id) -> bool {
    let mut below = [id, id];
    for above in lint.tree.ancestors(id) {
        let [child, grandchild] = below;
        match lint.tree.node(above) {
            Node::Command(Command::Func(_)) => {
                if !matches!(lint.tree.node(grandchild), Node::Redirect(_)) {
                    return true;
                }
            }
            Node::Command(Command::TestDecl(_)) => return true,
            _ => {}
        }
        below = [above, child];
    }
    false
}

fn loop_words(lint: &mut Lint<'_, '_>, id: Id, words: &[Word]) {
    if matches!(words, [word] if !holds_array(lint.tree, word) && word.parts.iter().all(|part| match part {
        WordPart::Lit(lit) => !globs(&lit.value),
        WordPart::Single(_) | WordPart::Double(_) => true,
        _ => false,
    }) && brace_spans(word).is_empty())
    {
        return;
    }
    for word in words {
        if matches!(word.parts.last(), Some(WordPart::Lit(lit)) if lit.value.ends_with(',')) {
            let fix = vec![Edit::tail(
                word.end().offset() as usize,
                1,
                "",
                lint.depth(id) + 2,
            )];
            lint.fixable(
                2258,
                Severity::Warning,
                (word.pos().offset() as usize, word.end().offset() as usize),
                "Blanks separate the words of a loop, so this comma is part of the value.",
                fix,
            );
        }
    }
}
