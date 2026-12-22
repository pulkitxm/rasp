use std::collections::{BTreeMap, HashMap};

use crate::ast::{Command, ParamExp, Word, WordPart};
use crate::lint::flow::func_names;
use crate::lint::tree::{Id, Tree};
use crate::lint::vars::has_fallback;
use crate::lint::words::{is_name, literal, param_name};
use crate::lint::{Lint, Severity};
use crate::walk::Node;

struct Call {
    id: Id,
    bare: bool,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut readers: BTreeMap<&str, Id> = BTreeMap::new();
    let mut calls: HashMap<String, Vec<Call>> = HashMap::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Func(func))
                if reads_arguments(tree, id)
                    && !lint.directives.disables(2120, tree.span(id).0) =>
            {
                readers.extend(
                    func_names(func)
                        .filter(|name| is_name(name))
                        .map(|name| (name, id)),
                );
            }
            Node::Command(Command::Call(call)) => {
                if let Some(name) = call.args.first().and_then(literal) {
                    let bare = call.args.len() == 1;
                    calls.entry(name).or_default().push(Call { id, bare });
                }
            }
            _ => {}
        }
    }
    for (name, func) in readers {
        let Some(calls) = calls
            .get(name)
            .filter(|calls| calls.iter().all(|call| call.bare))
        else {
            continue;
        };
        lint.span(
            2120,
            Severity::Warning,
            tree.function(func),
            format!("`{name}` reads arguments, but every call here passes none"),
        );
        for call in calls {
            lint.span(
                2119,
                Severity::Info,
                tree.command(call.id),
                format!("Pass \"$@\" to `{name}` if it should see the arguments of the script"),
            );
        }
    }
}

fn reads_arguments(tree: &Tree<'_>, func: Id) -> bool {
    let mut reads = false;
    for id in tree.within(func) {
        let inner = tree
            .ancestors(id)
            .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))));
        match tree.node(id) {
            Node::Command(Command::Call(call)) if sets_arguments(&call.args) => return false,
            Node::Command(Command::Call(call)) if inner == Some(func) => {
                reads |= trap_reads(&call.args);
            }
            Node::Part(WordPart::Param(param)) if inner == Some(func) => {
                let outside = on_body(tree, id, func);
                reads |= is_argument(param) && !has_fallback(param) && !outside;
            }
            _ => {}
        }
    }
    reads
}

fn is_argument(param: &ParamExp) -> bool {
    param_name(param).is_some_and(|name| {
        matches!(name, "@" | "*" | "#")
            || (name != "0" && name.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

fn sets_arguments(args: &[Word]) -> bool {
    let mut words = args.iter().map(literal);
    words.next().flatten().as_deref() == Some("set")
        && words.any(|word| word.is_none_or(|word| word == "--" || !word.starts_with('-')))
}

fn trap_reads(args: &[Word]) -> bool {
    let mut words = args.iter().map(literal);
    words.next().flatten().as_deref() == Some("trap")
        && words.next().flatten().is_some_and(|handler| {
            handler.split('$').skip(1).any(|rest| {
                let name = rest.strip_prefix('{').unwrap_or(rest);
                name.starts_with(['1', '2', '3', '4', '5', '6', '7', '8', '9'])
            })
        })
}

fn on_body(tree: &Tree<'_>, id: Id, func: Id) -> bool {
    tree.ancestors(id)
        .take_while(|id| *id != func)
        .last()
        .is_some_and(|body| {
            tree.ancestors(id)
                .take_while(|id| *id != body)
                .last()
                .is_some_and(|id| matches!(tree.node(id), Node::Redirect(_)))
        })
}
