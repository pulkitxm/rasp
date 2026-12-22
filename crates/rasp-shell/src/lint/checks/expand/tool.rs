use super::super::super::flow::plain;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use crate::ast::{Command, Word};
use crate::walk::Node;

pub(super) fn base(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or_default()
}

pub(super) fn command_of(tree: &Tree<'_>, id: Id) -> Option<Id> {
    let stmt = tree
        .ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Stmt(_)))?;
    tree.children(stmt)
        .find(|id| matches!(tree.node(*id), Node::Command(_)))
}

fn exec_target(args: &[Word]) -> Option<usize> {
    let mut at = 1;
    while let Some(flag) = args
        .get(at)
        .and_then(literal)
        .and_then(|word| word.strip_prefix('-').map(str::to_owned))
    {
        at += if flag.ends_with('a') { 2 } else { 1 };
    }
    (at < args.len()).then_some(at)
}

pub(super) fn target(args: &[Word]) -> Option<usize> {
    let name = args.first().and_then(literal)?;
    let at = match base(&name) {
        "exec" => exec_target(args)?,
        "command" | "builtin" | "run" | "busybox" => 1,
        _ => 0,
    };
    let name = args.get(at).and_then(literal)?;
    if base(&name) != "find" {
        return Some(at);
    }
    let run = args
        .iter()
        .position(|word| matches!(plain(word), Some("-exec" | "-execdir" | "-ok" | "-okdir")));
    Some(run.map_or(at, |run| run + 1))
}

pub(super) fn tool(cmd: &Command) -> Option<String> {
    match cmd {
        Command::Call(call) => {
            let name = call.args.get(target(&call.args)?).and_then(literal)?;
            Some(base(&name).to_owned())
        }
        Command::Decl(decl) => Some(decl.variant.value.clone()),
        Command::Let(_) => Some("let".to_owned()),
        _ => None,
    }
}
