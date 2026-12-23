use super::super::super::flow::plain;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use crate::ast::{Command, Word};
use crate::lint::names;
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

pub(super) enum Step {
    Enter(Id),
    Leave(Id),
}

pub(super) fn steps(tree: &Tree<'_>) -> Vec<Step> {
    let mut open = vec![Step::Enter(0)];
    let mut steps = Vec::with_capacity(tree.len() * 2);
    let mut children = Vec::new();
    while let Some(step) = open.pop() {
        if let Step::Enter(id) = step {
            let redirects = |child: &Id| matches!(tree.node(*child), Node::Redirect(_));
            children.clear();
            children.extend(tree.children(id));
            open.push(Step::Leave(id));
            let last_first = || children.iter().rev().copied();
            open.extend(last_first().filter(|id| !redirects(id)).map(Step::Enter));
            open.extend(last_first().filter(redirects).map(Step::Enter));
        }
        steps.push(step);
    }
    steps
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

pub(super) fn invoked(args: &[Word]) -> Option<usize> {
    let name = args.first().and_then(literal)?;
    match base(&name) {
        "exec" => exec_target(args),
        "command" | "builtin" | "run" | "busybox" => Some(1),
        _ => Some(0),
    }
}

fn target(args: &[Word]) -> Option<usize> {
    let at = invoked(args)?;
    let name = args.get(at).and_then(literal)?;
    if base(&name) != "find" {
        return Some(at);
    }
    let run = args
        .iter()
        .position(|word| plain(word).is_some_and(|text| names::FIND_RUNS.contains(&text)));
    Some(run.map_or(at, |run| run + 1))
}

pub(super) fn utility(args: &[Word]) -> Option<String> {
    let name = args.get(invoked(args)?).and_then(literal)?;
    Some(base(&name).to_owned())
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
