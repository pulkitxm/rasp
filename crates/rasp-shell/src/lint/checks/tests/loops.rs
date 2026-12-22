use std::collections::HashSet;

use super::cond::{is_brace, operator_start, source};
use super::names::writes;
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, Loop, ParamExp, ParamPrefix, Word, WordPart};
use crate::lint::flow::is_assign_op;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::param_name;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::For(cmd)) if !cmd.select => {
                if let Loop::Words(iter) = &cmd.header
                    && let [name] = iter.names.as_slice()
                {
                    values(lint, id, &name.value);
                }
            }
            Node::Redirect(_) if !matches!(lint.shell, Shell::Dash | Shell::Busybox) => {
                redirect(lint, id);
            }
            _ => {}
        }
    }
}

fn param(word: &Word) -> Option<&ParamExp> {
    let part = match word.parts.as_slice() {
        [WordPart::Double(double)] => match double.parts.as_slice() {
            [part] => part,
            _ => return None,
        },
        [part] => part,
        _ => return None,
    };
    match part {
        WordPart::Param(param) => Some(param),
        _ => None,
    }
}

fn whole_array(word: &Word) -> Option<&str> {
    let param = param(word)?;
    let all = match &param.index {
        Some(ArithmExpr::Word(word)) => crate::lint::flow::plain(word) == Some("@"),
        _ => false,
    };
    let plain = param.slice.is_none()
        && param.repl.is_none()
        && param.exp.is_none()
        && param.prefix != ParamPrefix::Excl;
    param_name(param).filter(|_| all && plain)
}

fn values(lint: &mut Lint<'_, '_>, id: Id, name: &str) {
    let tree = lint.tree;
    let mut arrays: Vec<(&str, Id)> = Vec::new();
    let mut body = None;
    for child in tree.children(id) {
        match tree.node(child) {
            Node::List("in") => {
                for (id, word) in tree.words(child) {
                    if let Some(array) = whole_array(word)
                        && !arrays.iter().any(|(known, _)| *known == array)
                    {
                        arrays.push((array, id));
                    }
                }
            }
            Node::List("do") => body = Some(child),
            _ => {}
        }
    }
    let (Some(body), false) = (body, arrays.is_empty()) else {
        return;
    };
    let mut reported = HashSet::new();
    for id in tree.within(body) {
        let mut written = false;
        writes(tree, id, &mut |found| written = written || found == name);
        if written {
            return;
        }
        let Node::Part(WordPart::Param(param)) = tree.node(id) else {
            continue;
        };
        let Some((_, word)) = arrays
            .iter()
            .find(|(array, _)| Some(*array) == param_name(param))
        else {
            continue;
        };
        let Some(span) = used_index(tree, id, param, name) else {
            continue;
        };
        if reported.insert(*word) {
            lint.at(
                2302,
                Severity::Warning,
                *word,
                "This loop runs over the values of the array. Use `\"${!array[@]}\"` for the indexes.",
            );
        }
        lint.span(
            2303,
            Severity::Warning,
            span,
            "The loop variable holds a value of this array, not an index.",
        );
    }
}

fn used_index(tree: &Tree<'_>, id: Id, param: &ParamExp, name: &str) -> Option<(usize, usize)> {
    let Some(ArithmExpr::Word(index)) = &param.index else {
        return None;
    };
    let text = source(tree, id);
    if crate::lint::flow::plain(index) == Some(name) {
        let nested = tree
            .ancestors(id)
            .take_while(|id| !matches!(tree.node(*id), Node::Stmt(_)))
            .any(|id| matches!(tree.node(id), Node::Part(WordPart::Param(_))));
        return (text.contains(&format!("[{name}]")) && !(param.naked_index() && nested))
            .then(|| tree.span(id));
    }
    let used = match index.parts.as_slice() {
        [WordPart::Param(value)] => {
            param_name(value) == Some(name) && value.simple() && !param.naked_index()
        }
        _ => false,
    };
    let (start, stop) = (index.pos().offset() as usize, index.end().offset() as usize);
    let tight = tree
        .src
        .get(..start)
        .is_some_and(|text| text.ends_with('['))
        && tree
            .src
            .get(stop..)
            .is_some_and(|text| text.starts_with(']'));
    (used && tight).then_some((start, stop))
}

fn redirect(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(stmt) = tree.parent(id) else {
        return;
    };
    let Node::Stmt(stmt) = tree.node(stmt) else {
        return;
    };
    let runs = match &stmt.cmd {
        Some(Command::Call(call)) => !call.args.is_empty(),
        Some(Command::Decl(_) | Command::Let(_) | Command::Coproc(_)) => true,
        _ => false,
    };
    let Node::Redirect(redirect) = tree.node(id) else {
        return;
    };
    if !runs {
        return;
    }
    for word in [Some(&redirect.word), redirect.body()]
        .into_iter()
        .flatten()
        .filter(|word| !is_brace(word))
    {
        for part in word.parts.iter().flat_map(|part| match part {
            WordPart::Double(double) => double.parts.as_slice(),
            _ => std::slice::from_ref(part),
        }) {
            if let WordPart::Arithm(part) = part
                && !part.bracket
            {
                changes(lint, &part.x);
            }
        }
    }
}

fn changes(lint: &mut Lint<'_, '_>, expr: &ArithmExpr) {
    let mut stack = vec![expr];
    while let Some(expr) = stack.pop() {
        let (op, start) = match expr {
            ArithmExpr::Binary(expr) => {
                stack.push(&expr.y);
                stack.push(&expr.x);
                let from = expr.x.end().offset() as usize;
                (expr.op, operator_start(lint.tree.src, from))
            }
            ArithmExpr::Unary(expr) => (expr.op, expr.op_pos.offset() as usize),
            _ => continue,
        };
        if is_assign_op(op) || matches!(op, Token::AddAdd | Token::SubSub) {
            let len = match op {
                Token::Assgn => 1,
                Token::ShlAssgn | Token::ShrAssgn => 3,
                _ => 2,
            };
            lint.span(
                2257,
                Severity::Warning,
                (start, start + len),
                "Some shells drop a change that happens inside a redirection. Do it before the command.",
            );
        }
    }
}
