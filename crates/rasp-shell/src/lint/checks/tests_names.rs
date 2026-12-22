use std::collections::HashSet;

use super::super::flow::{arithm_name, is_assign_op};
use super::super::tree::Tree;
use super::super::words::{assign_name, command_name, is_name, literal, param_name};
use crate::ast::{ArithmExpr, Command, Loop, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn assigned(tree: &Tree<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(cmd) => command_names(cmd, &mut names),
            Node::Part(WordPart::Param(param)) => {
                if let Some(exp) = &param.exp
                    && matches!(exp.op, Token::Assgn | Token::ColAssgn)
                {
                    names.extend(param_name(param).map(str::to_owned));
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
                if let ArithmExpr::Word(word) = target {
                    names.extend(arithm_name(word).map(str::to_owned));
                }
            }
            _ => {}
        }
    }
    names
}

fn command_names(cmd: &Command, names: &mut HashSet<String>) {
    match cmd {
        Command::Call(call) if call.args.is_empty() => {
            names.extend(
                call.assigns
                    .iter()
                    .filter_map(assign_name)
                    .map(str::to_owned),
            );
        }
        Command::Decl(decl) => {
            names.extend(decl.args.iter().filter_map(assign_name).map(str::to_owned));
        }
        Command::For(cmd) => {
            if let Loop::Words(iter) = &cmd.header {
                names.extend(iter.names.iter().map(|name| name.value.clone()));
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
                names.extend(
                    call.args
                        .iter()
                        .skip(1)
                        .filter_map(literal)
                        .map(|name| name.split('[').next().unwrap_or_default().to_owned())
                        .filter(|name| is_name(name)),
                );
            }
        }
        _ => {}
    }
}
