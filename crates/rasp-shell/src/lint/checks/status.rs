use super::super::tree::{Id, Tree};
use super::super::words::{brace_spans, closes_test, literal, outside, part_literal};
use super::commands::{Arg, Cmd, only_param, options, simple_name, stmt_span};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, BinaryCmd, Command, Stmt, TestExpr, Word, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

const READ: &str = "Eersa:d:i:n:N:p:t:u:";

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>, exits: bool) {
    match cmd.name.as_deref() {
        Some("read") => read(lint, cmd),
        Some("cd" | "pushd" | "popd") if !exits => change(lint, cmd),
        _ => {}
    }
}

fn read(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let args = cmd.args();
    let polls = options(args, READ).is_some_and(|options| {
        options
            .iter()
            .find(|(flag, _)| *flag == 't')
            .and_then(|(_, at)| args.get((*at)?))
            .and_then(|(_, word)| literal(word))
            .is_some_and(|text| text == "0")
    });
    if !cmd.has_flag("r") && !polls {
        let span = cmd.word(lint.tree);
        lint.span(
            2162,
            Severity::Info,
            span,
            "`read` removes backslashes. Add `-r` to keep them.",
        );
    }
}

fn goes_up(tree: &Tree<'_>, word: &Word) -> bool {
    let braces = brace_spans(word);
    let up = |text: &str| text.bytes().all(|b| matches!(b, b'.' | b'/' | b'\r'));
    word.parts.iter().all(|part| match part {
        WordPart::Glob(_) => true,
        WordPart::Lit(_) => {
            let span = (part.pos().offset() as usize, part.end().offset() as usize);
            let kept = outside(&braces, span);
            kept.into_iter().all(|span| up(tree.text(span)))
        }
        _ => part_literal(part, false).is_some_and(|text| up(&text)),
    })
}

fn change(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let args = cmd.args();
    let stack = !cmd.is("cd");
    if (stack && cmd.has_flag("n"))
        || (cmd.first() == cmd.name && matches!(args, [(_, word)] if goes_up(lint.tree, word)))
        || matches!(args, [(_, word)] if matches!(word.parts.as_slice(), [WordPart::Proc(_)]))
        || guarded(lint.tree, cmd.id)
        || ends_function(lint.tree, cmd.id)
    {
        return;
    }
    let span = stmt_span(lint.tree, cmd.id);
    let fix = vec![Edit::tail(span.1, 0, " || exit", lint.depth(cmd.id))];
    lint.fixable(
        2164,
        Severity::Warning,
        span,
        "Add `|| exit` or `|| return`. The commands after this one run in the wrong directory when it fails.", fix);
}

fn result_of(tree: &Tree<'_>, list: Id) -> Option<Id> {
    let stmts: Vec<Id> = tree
        .children(list)
        .filter(|id| matches!(tree.node(*id), Node::Stmt(_)))
        .collect();
    match stmts.as_slice() {
        [.., before, last] if passes_status(tree, *last) => Some(*before),
        [.., last] => Some(*last),
        [] => None,
    }
}

fn passes_status(tree: &Tree<'_>, stmt: Id) -> bool {
    let Node::Stmt(node) = tree.node(stmt) else {
        return false;
    };
    let plain = node.redirs.is_empty() && !node.negated && !node.background;
    let Some(Command::Call(call)) = node.cmd.as_ref().filter(|_| plain) else {
        return false;
    };
    let (true, [name, args @ ..]) = (call.assigns.is_empty(), call.args.as_slice()) else {
        return false;
    };
    let status = match args {
        [] => true,
        [word] => tree.text((word.pos().offset() as usize, word.end().offset() as usize)) == "$?",
        _ => false,
    };
    status && matches!(literal(name).as_deref(), Some("exit" | "return"))
}

pub(super) fn is_last(tree: &Tree<'_>, stmt: Id) -> bool {
    let Some(list) = tree.parent(stmt) else {
        return true;
    };
    let stop = tree.after(list);
    let mut next = tree.after(stmt);
    while next < stop {
        if matches!(tree.node(next), Node::Stmt(_)) {
            return false;
        }
        next = tree.after(next);
    }
    true
}

pub(super) fn guarded(tree: &Tree<'_>, id: Id) -> bool {
    let mut inner = id;
    let mut stmt = id;
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Command(Command::Binary(binary))
                if matches!(binary.op, Token::AndAnd | Token::OrOr) && inner == id + 1 =>
            {
                return true;
            }
            Node::List("cond") if is_last(tree, stmt) => return true,
            Node::Stmt(_) => stmt = id,
            _ => {}
        }
        inner = id;
    }
    false
}

pub(super) fn function_body(tree: &Tree<'_>, id: Id) -> Option<Id> {
    if !matches!(tree.node(id), Node::Command(Command::Func(_))) {
        return None;
    }
    let command = |id: Id| {
        tree.children(id)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))
    };
    let stmt = |id: Id| {
        tree.children(id)
            .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
    };
    let mut body = command(stmt(id)?)?;
    while let Node::Command(Command::Binary(_)) = tree.node(body) {
        body = command(stmt(body)?)?;
    }
    Some(body)
}

fn ends_function(tree: &Tree<'_>, id: Id) -> bool {
    let mut path = vec![id];
    for id in tree.ancestors(id) {
        if matches!(tree.node(id), Node::Command(Command::TestDecl(_))) {
            return true;
        }
        if let Some(body) = function_body(tree, id)
            && path.contains(&body)
        {
            return match tree.node(body) {
                Node::Command(Command::Block(_)) => tree
                    .children(body)
                    .next()
                    .and_then(|list| result_of(tree, list))
                    .is_some_and(|last| path.contains(&last)),
                Node::Command(Command::Subshell(_) | Command::Arithm(_)) => false,
                _ => true,
            };
        }
        path.push(id);
    }
    false
}

pub(super) fn stops_on_error(tree: &Tree<'_>) -> bool {
    turns_on(tree, 'e', "errexit")
}

pub(super) fn sets_errexit(cmd: &Cmd<'_>) -> bool {
    sets(cmd, "errexit")
}

pub(super) fn takes_globs_literally(tree: &Tree<'_>) -> bool {
    turns_on(tree, 'f', "noglob")
}

fn turns_on(tree: &Tree<'_>, letter: char, option: &str) -> bool {
    let line = tree.src.lines().next().unwrap_or_default();
    if line.starts_with("#!")
        && line
            .match_indices([' ', '\t'])
            .filter_map(|(at, _)| line.get(at + 1..)?.strip_prefix('-')?.split('-').next())
            .any(|flags| flags.contains(letter))
    {
        return true;
    }
    has_option(tree, option)
}

pub(super) fn has_option(tree: &Tree<'_>, option: &str) -> bool {
    (0..tree.len()).any(|id| {
        matches!(tree.node(id), Node::Command(Command::Call(_)))
            && sets(&Cmd::new(tree, id), option)
    })
}

fn sets(cmd: &Cmd<'_>, option: &str) -> bool {
    let short = match option {
        "errexit" => Some("e"),
        "noglob" => Some("f"),
        _ => None,
    };
    let long = match cmd.name.as_deref() {
        Some("set") => "o",
        Some("shopt") => "s",
        _ => return false,
    };
    (long == "o" && short.is_some_and(|flag| cmd.has_flag(flag)))
        || (cmd.has_flag(long)
            && cmd
                .args()
                .iter()
                .any(|(_, word)| literal(word).is_some_and(|text| text == option)))
}

pub(super) fn fallback(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Command(Command::Binary(binary)) = tree.node(id) else {
        return;
    };
    let Some((inner, last)) = and_or(binary) else {
        return;
    };
    if is_test(&inner.y) || harmless(tree, tree.after(id + 1)) || last.negated || guarded(tree, id)
    {
        return;
    }
    let start = inner.op_pos.offset() as usize;
    lint.span(
        2015,
        Severity::Info,
        (start, start + 2),
        "`a && b || c` runs `c` when `b` fails too. Use `if` when that is not meant.",
    );
}

fn and_or(binary: &BinaryCmd) -> Option<(&BinaryCmd, &Stmt)> {
    match &binary.x.cmd {
        Some(Command::Binary(inner)) if inner.op == Token::AndAnd && binary.op == Token::OrOr => {
            Some((inner, &binary.y))
        }
        _ => None,
    }
}

fn first_word(stmt: &Stmt) -> Option<String> {
    match &stmt.cmd {
        Some(Command::Call(call)) => call.args.first().and_then(literal),
        _ => None,
    }
}

fn is_test(stmt: &Stmt) -> bool {
    matches!(stmt.cmd, Some(Command::Test(_)))
        || matches!(first_word(stmt).as_deref(), Some("[" | "test"))
}

fn harmless(tree: &Tree<'_>, stmt: Id) -> bool {
    let call = |id: &Id| matches!(tree.node(*id), Node::Command(Command::Call(_)));
    let Some(id) = tree.children(stmt).find(call) else {
        return false;
    };
    let cmd = Cmd::new(tree, id);
    let name = cmd.name.as_deref().and_then(|name| name.rsplit('/').next());
    cmd.words.is_empty()
        || matches!(
            name,
            Some("echo" | "exit" | "return" | "printf" | "true" | ":")
        )
}

fn is_status(word: &Word) -> bool {
    only_param(word).and_then(simple_name) == Some("?")
}

fn is_zero(word: &Word) -> bool {
    literal(word).as_deref() == Some("0")
}

pub(super) fn code_test(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Command(cmd) = tree.node(id) else {
        return;
    };
    let found = match cmd {
        Command::Call(_) => {
            let words: Vec<Arg<'_>> = tree.words(id).collect();
            match words.as_slice() {
                [(_, open), args @ .., (_, close)]
                    if open.lit().as_deref() == Some("[")
                        && close.lit().as_deref().is_some_and(closes_test) =>
                {
                    old_test(args)
                }
                _ => None,
            }
        }
        Command::Test(_) => new_test(tree, id + 1),
        Command::Arithm(cmd) => arithm_test(&cmd.x),
        _ => None,
    };
    if let Some(word) = found
        && !starts_function(tree, id)
    {
        let span = (word.pos().offset() as usize, word.end().offset() as usize);
        lint.span(
            2181,
            Severity::Style,
            span,
            "Test the command itself, as in `if command; then`, not `$?` after it.",
        );
    }
}

fn compared<'a>(left: &'a Word, right: &'a Word) -> Option<&'a Word> {
    if is_status(left) && is_zero(right) {
        Some(left)
    } else if is_zero(left) && is_status(right) {
        Some(right)
    } else {
        None
    }
}

fn old_test<'a>(args: &[Arg<'a>]) -> Option<&'a Word> {
    let mut args = args;
    let text = |arg: &Arg<'_>| literal(arg.1);
    loop {
        if let [bang, rest @ ..] = args
            && text(bang).as_deref() == Some("!")
        {
            args = rest;
        }
        match args {
            [open, inner @ .., close]
                if text(open).as_deref() == Some("(") && text(close).as_deref() == Some(")") =>
            {
                args = inner;
            }
            [(_, left), _, (_, right)] => return compared(left, right),
            _ => return None,
        }
    }
}

fn new_test<'a>(tree: &Tree<'a>, id: Id) -> Option<&'a Word> {
    let mut id = id;
    loop {
        match tree.node(id) {
            Node::Test(TestExpr::Paren(_)) => id += 1,
            Node::Test(TestExpr::Unary(unary)) if unary.op == Token::ExclMark => id += 1,
            Node::Test(TestExpr::Binary(binary)) => {
                return match (&binary.x, &binary.y) {
                    (TestExpr::Word(left), TestExpr::Word(right)) => compared(left, right),
                    _ => None,
                };
            }
            _ => return None,
        }
    }
}

fn arithm_test(expr: &ArithmExpr) -> Option<&Word> {
    let mut expr = expr;
    loop {
        match expr {
            ArithmExpr::Paren(paren) => expr = &paren.x,
            ArithmExpr::Unary(unary) if unary.op == Token::ExclMark => expr = &unary.x,
            ArithmExpr::Word(word) => return is_status(word).then_some(word),
            ArithmExpr::Binary(binary) => {
                return match (&binary.x, &binary.y) {
                    (ArithmExpr::Word(left), ArithmExpr::Word(right))
                        if matches!(
                            binary.op,
                            Token::Equal
                                | Token::Nequal
                                | Token::Lequal
                                | Token::Gequal
                                | Token::RdrIn
                                | Token::RdrOut
                                | Token::TsLss
                                | Token::TsGtr
                        ) =>
                    {
                        compared(left, right)
                    }
                    _ => None,
                };
            }
            _ => return None,
        }
    }
}

fn starts_function(tree: &Tree<'_>, id: Id) -> bool {
    let mut inner = id;
    let mut blocks = 0;
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Stmt(stmt) if stmt.negated || stmt.background => return false,
            Node::Stmt(_) => {}
            Node::Command(Command::Func(_)) => return true,
            Node::Command(Command::Block(_) | Command::Subshell(_)) => blocks += 1,
            Node::Command(Command::Binary(_) | Command::If(_)) if inner == id + 1 => {}
            Node::List("cond" | "block" | "subshell")
                if tree
                    .children(id)
                    .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
                    == Some(inner)
                    && blocks == 0 => {}
            _ => return false,
        }
        inner = id;
    }
    false
}
