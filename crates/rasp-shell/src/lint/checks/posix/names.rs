use std::collections::HashSet;

use super::super::super::flow::{arithm_name, is_assign_op, plain};
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{assign_name, is_name, param_name};
use super::Simple;
use super::tests::{bracket_words, operands};
use crate::ast::{ArithmExpr, Command, Loop, Stmt, TestExpr, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

fn prefixes_command(tree: &Tree<'_>, id: Id) -> bool {
    let command = tree.parent(id).map(|id| tree.node(id));
    match command {
        Some(Node::Command(Command::Call(call))) => !call.args.is_empty(),
        Some(Node::Command(Command::Decl(decl))) => decl
            .assigns
            .iter()
            .any(|assign| assign.pos().offset() as usize == tree.span(id).0),
        _ => false,
    }
}

fn mentioned(word: &Word, names: &mut HashSet<String>) {
    for part in &word.parts {
        mentioned_part(part, names);
    }
}

fn mentioned_part(part: &WordPart, names: &mut HashSet<String>) {
    match part {
        WordPart::Param(param) => names.extend(param_name(param).map(str::to_owned)),
        WordPart::Double(double) => {
            for part in &double.parts {
                mentioned_part(part, names);
            }
        }
        _ => {}
    }
}

fn bracket_checks(stmt: &Stmt, src: &str, names: &mut HashSet<String>) {
    let (Some(Command::Call(call)), Some(simple)) = (&stmt.cmd, Simple::new(stmt, src)) else {
        return;
    };
    let Some(args) = bracket_words(&simple) else {
        return;
    };
    let operands = operands(args);
    let checked = operands.unary.iter().filter_map(|at| {
        let text = args.get(*at)?.text.as_deref()?;
        matches!(text, "-n" | "-z" | "-v").then_some(at + 1)
    });
    for at in checked.chain(operands.plain.iter().copied()) {
        if let Some(word) = call.args.get(at + 1) {
            mentioned(word, names);
            names.extend(plain(word).map(str::to_owned));
        }
    }
}

fn test_checks(expr: &TestExpr, names: &mut HashSet<String>) {
    match expr {
        TestExpr::Word(word) => {
            mentioned(word, names);
            names.extend(plain(word).map(str::to_owned));
        }
        TestExpr::Binary(test) if matches!(test.op, Token::AndAnd | Token::OrOr) => {
            test_checks(&test.x, names);
            test_checks(&test.y, names);
        }
        TestExpr::Unary(test)
            if matches!(
                test.op,
                Token::TsEmpStr | Token::TsNempStr | Token::TsVarSet | Token::ExclMark
            ) =>
        {
            test_checks(&test.x, names);
        }
        TestExpr::Paren(test) => test_checks(&test.x, names),
        _ => {}
    }
}

fn builtin<'a>(args: &'a [Word], names: &mut HashSet<String>) {
    let words: Vec<Option<&'a str>> = args.iter().map(plain).collect();
    let mut add = |name: &str| {
        let name = name.split_once('[').map_or(name, |(name, _)| name);
        if is_name(name) {
            _ = names.insert(name.to_owned());
        }
    };
    match words.first().copied().flatten() {
        Some("read" | "mapfile" | "readarray") => {
            words.iter().skip(1).flatten().for_each(|name| add(name));
        }
        Some("getopts") => {
            if let Some(Some(name)) = words.get(2) {
                add(name);
            }
        }
        Some("printf") => {
            if let [_, Some("-v"), Some(name), ..] = words.as_slice() {
                add(name);
            }
        }
        _ => {}
    }
}

pub(super) fn assigned(tree: &Tree<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Assign(assign) => {
                if let Some(name) = assign_name(assign)
                    && !prefixes_command(tree, id)
                {
                    _ = names.insert(name.to_owned());
                }
            }
            Node::Stmt(stmt) => bracket_checks(stmt, tree.src, &mut names),
            Node::Command(Command::Test(test)) => test_checks(&test.x, &mut names),
            Node::Command(Command::For(cmd)) => {
                if let Loop::Words(iter) = &cmd.header {
                    names.extend(iter.names.iter().map(|name| name.value.clone()));
                }
            }
            Node::Command(Command::Call(call)) => builtin(&call.args, &mut names),
            Node::Part(WordPart::Param(param)) => {
                if let Some(exp) = &param.exp
                    && matches!(exp.op, Token::Assgn | Token::ColAssgn)
                    && let Some(name) = param_name(param)
                {
                    _ = names.insert(name.to_owned());
                }
            }
            Node::Arithm(expr) => {
                let target = match expr {
                    ArithmExpr::Binary(expr) if is_assign_op(expr.op) => &expr.x,
                    ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => {
                        &expr.x
                    }
                    _ => continue,
                };
                if let ArithmExpr::Word(word) = target
                    && let Some(name) = arithm_name(word)
                {
                    _ = names.insert(name.to_owned());
                }
            }
            _ => {}
        }
    }
    names
}
