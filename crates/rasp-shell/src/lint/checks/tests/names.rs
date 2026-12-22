use std::collections::HashSet;

use crate::ast::{ArithmExpr, Command, Loop, WordPart};
use crate::lint::flow::{arithm_name, is_assign_op};
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{assign_name, command_name, is_name, literal, param_name};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn assigned(tree: &Tree<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        writes(tree, id, &mut |name| {
            if !names.contains(name) {
                _ = names.insert(name.to_owned());
            }
        });
    }
    names
}

pub(super) fn writes(tree: &Tree<'_>, id: Id, found: &mut impl FnMut(&str)) {
    match tree.node(id) {
        Node::Command(cmd) => command_names(cmd, found),
        Node::Part(WordPart::Param(param)) => {
            if let Some(exp) = &param.exp
                && matches!(exp.op, Token::Assgn | Token::ColAssgn)
                && let Some(name) = param_name(param)
            {
                found(name);
            }
        }
        Node::Arithm(expr) => {
            let target = match expr {
                ArithmExpr::Binary(expr) if is_assign_op(expr.op) => &expr.x,
                ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => {
                    &expr.x
                }
                _ => return,
            };
            if let ArithmExpr::Word(word) = target
                && let Some(name) = arithm_name(word)
            {
                found(name);
            }
        }
        _ => {}
    }
}

fn command_names(cmd: &Command, found: &mut impl FnMut(&str)) {
    match cmd {
        Command::Call(call) if call.args.is_empty() => {
            call.assigns
                .iter()
                .filter_map(assign_name)
                .for_each(&mut *found);
        }
        Command::Decl(decl) => {
            decl.args
                .iter()
                .filter_map(assign_name)
                .for_each(&mut *found);
        }
        Command::For(cmd) => {
            if let Loop::Words(iter) = &cmd.header {
                for name in &iter.names {
                    found(&name.value);
                }
            }
        }
        Command::Call(call) => {
            let reads = command_name(cmd).is_some_and(|name| {
                matches!(
                    name.as_str(),
                    "read" | "mapfile" | "readarray" | "getopts" | "printf" | "wait"
                )
            });
            if reads {
                for name in call.args.iter().skip(1).filter_map(literal) {
                    let name = name.split('[').next().unwrap_or_default();
                    if is_name(name) {
                        found(name);
                    }
                }
            }
        }
        _ => {}
    }
}
