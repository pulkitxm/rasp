use std::collections::HashMap;

use super::cond::source;
use super::words::flag_text;
use super::{Lint, Severity};
use crate::ast::Command;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::is_name;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let aliases = (0..tree.len()).any(|id| is_call(tree, id) && command_word(tree, id) == "alias");
    if !aliases {
        return;
    }
    let mut unit: HashMap<String, (Id, bool)> = HashMap::new();
    let mut last = 0;
    for top in tree.children(0) {
        if !matches!(tree.node(top), Node::Stmt(_)) {
            continue;
        }
        let (start, _) = tree.span(top);
        let between = tree.src.get(last..start).unwrap_or_default();
        if between.replace("\\\n", "").contains('\n') {
            unit.clear();
        }
        for id in tree.within(top) {
            if is_call(tree, id) {
                call(lint, &mut unit, id);
            }
        }
        last = tree.stop(top);
    }
}

fn is_call(tree: &Tree<'_>, id: Id) -> bool {
    matches!(tree.node(id), Node::Command(Command::Call(_)))
}

pub(super) fn command_word<'a>(tree: &Tree<'a>, id: Id) -> &'a str {
    let first = tree.words(id).next();
    let text = first.map_or("", |(id, _)| source(tree, id));
    text.strip_prefix('\\').unwrap_or(text)
}

pub(super) fn command_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (mut start, mut stop) = tree.span(id);
    if let Some(stmt) = tree.parent(id) {
        for id in tree.children(stmt) {
            if matches!(tree.node(id), Node::Redirect(_)) {
                let span = tree.span(id);
                start = start.min(span.0);
                stop = stop.max(span.1);
            }
        }
    }
    let text = tree.src.get(start..stop).unwrap_or_default();
    let escaped = text
        .strip_prefix('\\')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
    (start + usize::from(escaped), stop)
}

fn call(lint: &mut Lint<'_, '_>, unit: &mut HashMap<String, (Id, bool)>, id: Id) {
    let tree = lint.tree;
    let name = command_word(tree, id);
    if let Some((alias, seen)) = unit.get_mut(name) {
        if !std::mem::replace(seen, true) {
            lint.at(
                2262,
                Severity::Warning,
                *alias,
                "The shell read this whole line before the alias existed. Use a function.",
            );
        }
        lint.span(
            2263,
            Severity::Info,
            command_span(tree, id),
            "The alias is defined in the same line or block, so it has no effect here.",
        );
    }
    if name != "alias" {
        return;
    }
    for (id, word) in tree.words(id).skip(1) {
        let mut text = String::new();
        flag_text(&word.parts, &mut text);
        if let Some((name, _)) = text.split_once('=')
            && is_name(name)
        {
            _ = unit.entry(name.to_owned()).or_insert((id, false));
        }
    }
}
