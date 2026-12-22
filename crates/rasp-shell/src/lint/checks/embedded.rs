use std::collections::HashMap;

use super::super::context::{Context, context};
use super::super::tree::Id;
use super::super::words::{assign_name, literal, param_name, unescape};
use super::commands::{Cmd, flagged};
use super::{Lint, Severity};
use crate::ast::{Assign, Command, Loop, ParamPrefix, WordPart};
use crate::walk::Node;

type Quoted<'a> = HashMap<&'a str, bool>;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut quoted: Quoted<'_> = HashMap::new();
    let mut found = Vec::new();
    let mut pending: Vec<(Id, &Assign)> = Vec::new();
    for id in 0..tree.len() {
        while let Some((_, assign)) = pending.pop_if(|(after, _)| *after <= id) {
            set(&mut quoted, assign);
        }
        match tree.node(id) {
            Node::Command(Command::For(cmd)) => {
                if let Loop::Words(iter) = &cmd.header {
                    let value = iter
                        .items
                        .iter()
                        .any(|word| holds(&quoted, &word.parts, false));
                    for name in &iter.names {
                        _ = quoted.insert(name.value.as_str(), value);
                    }
                }
            }
            Node::Command(Command::Decl(_)) => found.extend(exported(lint, &quoted, id)),
            Node::Command(Command::Call(_)) => printed(lint, &mut quoted, id),
            Node::Assign(assign) if assign.array.is_none() && !assign.naked && stays(lint, id) => {
                pending.push((tree.after(id), assign));
            }
            Node::Part(WordPart::Param(param))
                if param.prefix != ParamPrefix::Length
                    && param_name(param).is_some_and(|name| quoted.get(name) == Some(&true))
                    && split(lint, id) =>
            {
                found.push(id);
            }
            _ => {}
        }
    }
    for id in found {
        lint.at(
            2090,
            Severity::Warning,
            id,
            "Quotes inside this value are kept as text. Use an array.",
        );
    }
}

fn set<'a>(quoted: &mut Quoted<'a>, assign: &'a Assign) {
    if let Some(name) = assign_name(assign) {
        let value = assign
            .value
            .as_ref()
            .is_some_and(|word| holds(quoted, &word.parts, false));
        _ = quoted.insert(name, value);
    }
}

fn split(lint: &Lint<'_, '_>, id: Id) -> bool {
    let tree = lint.tree;
    if !matches!(
        context(tree, lint.shell, id),
        Context::Argument | Context::CommandName | Context::Redirect
    ) {
        return false;
    }
    let call = tree
        .ancestors(id)
        .take_while(|id| !matches!(tree.node(*id), Node::Stmt(_)))
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Call(_))));
    call.is_none_or(|id| {
        Cmd::new(tree, id)
            .name
            .is_none_or(|name| name.rsplit('/').next() != Some("eval"))
    })
}

fn stays(lint: &Lint<'_, '_>, id: Id) -> bool {
    let tree = lint.tree;
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Command(Command::Call(call)) => call.args.is_empty(),
        Node::Command(Command::Decl(_)) => !declares(lint, parent, &["a", "A", "f", "F"]),
        _ => false,
    }
}

fn declares(lint: &Lint<'_, '_>, id: Id, names: &[&str]) -> bool {
    lint.tree.children(id).any(|id| {
        matches!(lint.tree.node(id), Node::Assign(Assign { value: Some(word), name: None, .. })
            if flagged(&[(id, word)], names))
    })
}

fn exported(lint: &Lint<'_, '_>, quoted: &Quoted<'_>, id: Id) -> Vec<Id> {
    let tree = lint.tree;
    let Node::Command(Command::Decl(decl)) = tree.node(id) else {
        return Vec::new();
    };
    if decl.variant.value != "export" && !declares(lint, id, &["x"]) {
        return Vec::new();
    }
    tree.children(id)
        .filter(|id| {
            matches!(tree.node(*id), Node::Assign(assign)
                if assign.naked && assign_name(assign).is_some_and(|name| quoted.get(name) == Some(&true)))
        })
        .collect()
}

fn printed<'a>(lint: &Lint<'_, 'a>, quoted: &mut Quoted<'a>, id: Id) {
    let cmd = Cmd::new(lint.tree, id);
    if !cmd.is("printf") {
        return;
    }
    let [(_, flag), (_, name), values @ ..] = cmd.args() else {
        return;
    };
    if let (Some("-v"), [WordPart::Lit(name)]) = (literal(flag).as_deref(), name.parts.as_slice()) {
        let value = values
            .iter()
            .any(|(_, word)| holds(quoted, &word.parts, false));
        _ = quoted.insert(name.value.as_str(), value);
    }
}

fn holds(quoted: &Quoted<'_>, parts: &[WordPart], inside: bool) -> bool {
    parts.iter().any(|part| match part {
        WordPart::Lit(lit) => marks(&unescape(&lit.value, inside)),
        WordPart::Single(single) => marks(&single.value),
        WordPart::Double(double) => !double.dollar && holds(quoted, &double.parts, true),
        WordPart::Param(param) => {
            param.simple() && param_name(param).is_some_and(|name| quoted.get(name) == Some(&true))
        }
        _ => false,
    })
}

fn marks(text: &str) -> bool {
    text.contains('"')
        || text.starts_with('\'')
        || text.ends_with('\'')
        || [" '", "' ", "='", ":'", "\\ "]
            .iter()
            .any(|mark| text.contains(mark))
}
