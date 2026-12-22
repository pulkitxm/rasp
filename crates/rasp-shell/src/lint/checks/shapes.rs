use std::collections::HashSet;

use super::super::flow::{arithm_name, has_braces, is_assign_op};
use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, is_name, literal, param_name};
use super::commands::{Cmd, flagged, leading};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, Loop, Redirect, TestExpr, Word, WordPart};
use crate::lint::shell::Shell;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id, lastpipe: bool) {
    match lint.tree.node(id) {
        Node::Command(Command::For(_)) => same_name(lint, id),
        Node::Command(Command::Call(_)) => {
            let cmd = Cmd::new(lint.tree, id);
            called(lint, &cmd);
            leaves(lint, &cmd, lastpipe);
        }
        Node::Command(Command::Time(_)) => timed(lint, id),
        Node::Word(word) => classes(lint, id, word),
        Node::Assign(_) => search_path(lint, id),
        _ => {}
    }
}

fn called(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let base = cmd.base();
    match base.as_deref() {
        Some("tempfile") => {
            let span = cmd.word(lint.tree);
            lint.span(
                2186,
                Severity::Warning,
                span,
                "`tempfile` is obsolete. Use `mktemp`.",
            );
        }
        Some("grep") => pattern(lint, cmd),
        _ => {}
    }
    if cmd.name.as_deref().and_then(|name| name.rsplit('/').next()) == Some("test") {
        compared(lint, cmd.id);
    }
    if cmd.first().as_deref() == Some("time")
        && let [(_, flag), _, ..] = cmd.rest()
        && untimed(flag)
    {
        let span = cmd.word(lint.tree);
        report_time(lint, span);
    }
}

fn untimed(flag: &Word) -> bool {
    leading(flag).starts_with('-')
        && !matches!(flag.parts.as_slice(), [WordPart::Lit(lit)] if lit.value == "-p")
}

fn report_time(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2023,
        Severity::Info,
        span,
        "The shell keyword `time` does not take this option. Use `command time`.",
    );
}

fn timed(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    if lint.shell == Shell::Ksh {
        return;
    }
    let inner = |id: Id| {
        tree.children(id)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))
    };
    let mut command = tree.children(id).next().and_then(inner);
    while let Some(id) = command
        && let Node::Command(Command::Binary(_)) = tree.node(id)
    {
        command = inner(id + 1);
    }
    let words = command.map_or_else(Vec::new, |id| Cmd::new(tree, id).words);
    if let [(_, flag), _, ..] = words.as_slice()
        && untimed(flag)
    {
        let start = tree.span(id).0;
        report_time(lint, (start, start + 4));
    }
}

fn compared(lint: &mut Lint<'_, '_>, id: Id) {
    let Some(Node::Stmt(stmt)) = lint.tree.parent(id).map(|id| lint.tree.node(id)) else {
        return;
    };
    let found: Vec<&Redirect> = stmt
        .redirs
        .iter()
        .filter(|redir| {
            matches!(redir.op, Token::RdrIn | Token::RdrOut | Token::RdrAll)
                && redir.fd.as_ref().is_none_or(|fd| fd.value != "2")
        })
        .collect();
    for redir in found {
        let span = (
            redir.pos().offset() as usize,
            redir.word.end().offset() as usize,
        );
        lint.span(
            2065,
            Severity::Warning,
            span,
            "This redirects to a file. Escape `<` and `>` to compare.",
        );
    }
}

fn pattern(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let skips = [
        "F",
        "o",
        "fixed-strings",
        "only-matching",
        "include",
        "exclude",
        "exclude-dir",
    ];
    if flagged(cmd.rest(), &skips) {
        return;
    }
    let first = cmd
        .rest()
        .iter()
        .find(|(_, word)| !leading(word).starts_with('-'));
    if let Some((id, word)) = first
        && literal(word).is_some_and(|text| like_file(&text))
    {
        lint.at(
            2022,
            Severity::Info,
            *id,
            "In a regular expression, `*` repeats the character before it.",
        );
    }
}

fn like_file(text: &str) -> bool {
    let mut before = None;
    let mut stars = 0;
    for c in text.chars() {
        if matches!(c, '[' | ']' | '^' | '$' | '\\' | '+') {
            return false;
        }
        if c == '*' {
            if !before.is_some_and(|c: char| c.is_ascii_alphanumeric()) {
                return false;
            }
            stars += 1;
        }
        before = Some(c);
    }
    stars > 0 && text.chars().count() > 2
}

fn loop_name<'a>(tree: &Tree<'a>, id: Id) -> Option<&'a str> {
    let Node::Command(Command::For(cmd)) = tree.node(id) else {
        return None;
    };
    if cmd.select {
        return None;
    }
    match &cmd.header {
        Loop::Words(iter) => iter.names.first().map(|name| name.value.as_str()),
        Loop::CStyle(header) => match &header.init {
            Some(ArithmExpr::Binary(expr)) if expr.op == Token::Assgn => match &expr.x {
                ArithmExpr::Word(word) => arithm_name(word),
                _ => None,
            },
            _ => None,
        },
    }
}

fn same_name(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(name) = loop_name(tree, id).filter(|name| *name != "_") else {
        return;
    };
    let outer = tree
        .ancestors(id)
        .find(|id| loop_name(tree, *id) == Some(name));
    if let Some(outer) = outer {
        let start = tree.span(id).0;
        lint.span(
            2165,
            Severity::Warning,
            (start, start + 3),
            "This loop changes the variable of the loop around it.",
        );
        let start = tree.span(outer).0;
        lint.span(
            2167,
            Severity::Warning,
            (start, start + 3),
            "A loop inside this one changes its variable.",
        );
    }
}

fn search_path(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Assign(assign) = tree.node(id) else {
        return;
    };
    let alone = tree.parent(id).is_some_and(
        |id| matches!(tree.node(id), Node::Command(Command::Call(call)) if call.args.is_empty()),
    );
    let whole = !assign.append && assign.index.is_none() && assign.array.is_none();
    if !alone || !whole || assign_name(assign) != Some("PATH") {
        return;
    }
    let mut text = String::new();
    let expands = assign
        .value
        .as_ref()
        .is_some_and(|value| known_text(&value.parts, &mut text));
    let one = (!expands || text.contains('/'))
        && !["/bin", "/sbin", ":"]
            .iter()
            .any(|part| text.contains(part));
    if one {
        let start = tree.span(id).0;
        lint.span(
            2123,
            Severity::Warning,
            (start, start + 4),
            "`PATH` is where the shell looks for commands. Use another name.",
        );
    }
}

fn known_text(parts: &[WordPart], text: &mut String) -> bool {
    let mut expands = false;
    for part in parts {
        match part {
            WordPart::Double(double) => expands |= known_text(&double.parts, text),
            WordPart::Lit(lit) => text.push_str(&lit.value),
            WordPart::Single(single) => text.push_str(&single.value),
            _ => expands = true,
        }
    }
    expands
}

fn classes(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let tree = lint.tree;
    if !word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains(":]")))
        || !expanded(tree, id)
    {
        return;
    }
    for part in &word.parts {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        if has_braces(&lit.value) {
            continue;
        }
        let base = lit.pos.offset() as usize;
        for (start, stop) in lone_classes(&lit.value) {
            lint.span(
                2101,
                Severity::Warning,
                (base + start, base + stop),
                "Put this class in another pair of brackets, as in `[[:digit:]]`.",
            );
        }
    }
}

fn expanded(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Command(Command::Call(_)) => {
            let cmd = Cmd::new(tree, parent);
            cmd.words.first().is_some_and(|(first, _)| *first != id) && !cmd.is("tr")
        }
        Node::Test(TestExpr::Word(_)) => !tree.parent(parent).is_some_and(|id| {
            matches!(tree.node(id), Node::Test(TestExpr::Binary(test))
                    if test.op == Token::TsReMatch)
        }),
        Node::Arithm(_) | Node::Part(_) => false,
        Node::List(name) => name == "in",
        _ => true,
    }
}

fn lone_classes(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut unclosed = HashSet::new();
    let mut at = 0;
    while let Some(rest) = text.get(at..) {
        let Some(next) = rest.find(['\\', '[']) else {
            break;
        };
        let start = at + next;
        if rest.get(next..).is_some_and(|rest| rest.starts_with('\\')) {
            at = start
                + 1
                + text
                    .get(start + 1..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8);
            continue;
        }
        match bracket(text.get(start + 1..).unwrap_or_default(), &mut unclosed) {
            Some((length, lone)) => {
                let stop = start + 1 + length;
                if lone {
                    found.push((start, stop));
                }
                at = stop;
            }
            None => at = start + 1,
        }
    }
    found
}

fn bracket(text: &str, unclosed: &mut HashSet<usize>) -> Option<(usize, bool)> {
    let body = text.strip_prefix(['!', '^']).unwrap_or(text);
    let mut inner = String::new();
    let mut rest = body;
    let mut passed = Vec::new();
    loop {
        if !inner.is_empty() {
            if unclosed.contains(&rest.len()) {
                unclosed.extend(passed);
                return None;
            }
            passed.push(rest.len());
        }
        if let Some(class) = rest.strip_prefix("[:")
            && let Some((name, after)) = class.split_once(":]")
            && name.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            inner.push('[');
            rest = after;
            continue;
        }
        let mut chars = rest.chars();
        let Some(c) = chars.next() else {
            unclosed.extend(passed);
            return None;
        };
        match c {
            ']' if !inner.is_empty() => {
                let lone = inner.len() > 1 && inner.starts_with(':') && inner.ends_with(':');
                return Some((text.len() - chars.as_str().len(), lone));
            }
            '\\' => {
                inner.push('\\');
                inner.extend(chars.next());
                if inner.starts_with("\\:") {
                    _ = inner.remove(0);
                }
            }
            c => inner.push(c),
        }
        rest = chars.as_str();
    }
}

fn leaves(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>, lastpipe: bool) {
    if !cmd.is("break") && !cmd.is("continue") {
        return;
    }
    let tree = lint.tree;
    let last_runs_here = lastpipe || lint.shell == Shell::Ksh;
    let mut inner = cmd.id;
    let mut apart = false;
    for id in tree.ancestors(cmd.id) {
        match tree.node(id) {
            Node::Command(Command::While(_) | Command::For(_)) => {
                if apart {
                    let span = super::commands::stmt_span(tree, cmd.id);
                    lint.span(
                        2106,
                        Severity::Warning,
                        span,
                        "This runs in a subshell, so it does not leave the loop.",
                    );
                }
                return;
            }
            Node::Command(Command::Subshell(_) | Command::Coproc(_))
            | Node::Part(WordPart::Cmd(_)) => apart = true,
            Node::Command(Command::Func(_)) if !apart => {
                inner = id;
                if !subshell_above(tree, id) {
                    return;
                }
                continue;
            }
            Node::Command(Command::Binary(binary))
                if matches!(binary.op, Token::Or | Token::OrAnd) =>
            {
                apart |= inner == id + 1 || !last_runs_here;
            }
            Node::Stmt(stmt) if stmt.background || stmt.coprocess => apart = true,
            _ => {}
        }
        inner = id;
    }
}

fn subshell_above(tree: &Tree<'_>, id: Id) -> bool {
    tree.ancestors(id)
        .take_while(|id| {
            !matches!(
                tree.node(*id),
                Node::Command(Command::While(_) | Command::For(_))
            )
        })
        .any(|id| matches!(tree.node(id), Node::Command(Command::Subshell(_))))
}

pub(super) fn sums(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut names: Option<HashSet<&str>> = None;
    for id in 0..tree.len() {
        let Node::Assign(assign) = tree.node(id) else {
            continue;
        };
        let alone = tree.parent(id).is_some_and(
            |id| matches!(tree.node(id), Node::Command(Command::Call(call)) if call.args.is_empty()),
        );
        let Some([WordPart::Lit(lit)]) = assign.value.as_ref().map(|word| word.parts.as_slice())
        else {
            continue;
        };
        let text = super::super::words::unescape(&lit.value, false);
        let Some((name, rest)) = text
            .find(['+', '-', '*'])
            .and_then(|at| text.split_at_checked(at))
        else {
            continue;
        };
        if !alone || !is_name(name) || rest.len() < 2 {
            continue;
        }
        if names.get_or_insert_with(|| assigned(tree)).contains(name)
            && let Some(value) = tree
                .children(id)
                .find(|id| matches!(tree.node(*id), Node::Word(_)))
        {
            lint.at(
                2100,
                Severity::Warning,
                value,
                "Use `$((...))` to calculate.",
            );
        }
    }
}

pub(super) fn assigned<'a>(tree: &Tree<'a>) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Assign(assign) if !in_front(tree, id) => names.extend(assign_name(assign)),
            Node::Redirect(redir) => names.extend(redir.fd.as_ref().and_then(|fd| {
                fd.value
                    .strip_prefix('{')
                    .and_then(|name| name.strip_suffix('}'))
            })),
            Node::Command(Command::Coproc(cmd)) => {
                names.extend(cmd.name.as_ref().and_then(super::super::flow::plain));
            }
            Node::Test(TestExpr::Unary(test)) if test.op == Token::TsVarSet => {
                if let TestExpr::Word(word) = &test.x {
                    names.extend(super::super::flow::plain(word));
                }
            }
            Node::Command(Command::For(cmd)) => {
                if let Loop::Words(iter) = &cmd.header {
                    names.extend(iter.names.iter().map(|name| name.value.as_str()));
                }
            }
            Node::Arithm(ArithmExpr::Binary(expr)) if is_assign_op(expr.op) => {
                if let ArithmExpr::Word(word) = &expr.x {
                    names.extend(arithm_name(word));
                }
            }
            Node::Arithm(ArithmExpr::Unary(expr)) => {
                if let (Token::AddAdd | Token::SubSub, ArithmExpr::Word(word)) = (expr.op, &expr.x)
                {
                    names.extend(arithm_name(word));
                }
            }
            Node::Part(WordPart::Param(param))
                if param
                    .exp
                    .as_ref()
                    .is_some_and(|exp| matches!(exp.op, Token::Assgn | Token::ColAssgn)) =>
            {
                names.extend(param_name(param));
            }
            Node::Command(Command::Call(_)) => {
                let cmd = Cmd::new(tree, id);
                if matches!(
                    cmd.name.as_deref(),
                    Some("read" | "printf" | "getopts" | "mapfile" | "readarray" | "wait")
                ) {
                    names.extend(
                        cmd.args()
                            .iter()
                            .filter_map(|(_, word)| super::super::flow::plain(word)),
                    );
                }
            }
            _ => {}
        }
    }
    names
}

fn in_front(tree: &Tree<'_>, id: Id) -> bool {
    tree.parent(id).is_some_and(
        |id| matches!(tree.node(id), Node::Command(Command::Call(call)) if !call.args.is_empty()),
    )
}
