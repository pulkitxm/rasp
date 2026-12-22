use super::super::super::tree::{Id, Tree};
use super::super::super::words::{literal, part_literal};
use super::command::leading_text;
use super::tool::{base, invoked};
use super::{Lint, Severity, mark, word_span};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;
use std::collections::{BTreeSet, HashMap};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut used = Vec::new();
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id)
            && let Some(at) = passed(&call.args)
            && let Some((word_id, word)) = tree.words(id).nth(at)
            && word
                .parts
                .iter()
                .all(|part| matches!(part, WordPart::Lit(_)))
            && let Some(name) = literal(word)
        {
            used.push((word_id, name));
        }
    }
    if used.is_empty() {
        return;
    }
    let defined = definitions(tree);
    let mut reported = BTreeSet::new();
    for (word, name) in used {
        let Some(place) = defined.get(&name) else {
            continue;
        };
        mark(
            lint,
            2033,
            Severity::Warning,
            word,
            format!("Another program cannot run the shell function or alias `{name}`."),
        );
        if reported.insert(*place) {
            lint.span(
                2032,
                Severity::Info,
                definition_span(tree, *place),
                format!("`{name}` is given to another program, which cannot run it."),
            );
        }
    }
}

fn definition_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    if matches!(tree.node(id), Node::Command(_)) {
        tree.function(id)
    } else {
        word_span(tree, id)
    }
}

fn passed(args: &[Word]) -> Option<usize> {
    let start = invoked(args)?;
    let name = args.get(start).and_then(literal)?;
    let nth = match base(&name) {
        "chroot" | "doas" | "screen" | "sudo" | "tmux" | "xargs" => 0,
        "ssh" | "timeout" => 1,
        "find" => {
            return args
                .iter()
                .position(|word| {
                    matches!(
                        literal(word).as_deref(),
                        Some("-exec" | "-execdir" | "-ok" | "-okdir")
                    )
                })
                .map(|at| at + 1);
        }
        _ => return None,
    };
    args.iter()
        .enumerate()
        .skip(start + 1)
        .skip_while(|(_, word)| option_text(word).starts_with('-'))
        .nth(nth)
        .map(|(at, _)| at)
}

fn option_text(word: &Word) -> String {
    word.parts
        .iter()
        .map(|part| match part {
            WordPart::Double(double) => double
                .parts
                .iter()
                .filter_map(|part| part_literal(part, true))
                .collect(),
            part => part_literal(part, false).unwrap_or_default(),
        })
        .collect()
}

fn definitions(tree: &Tree<'_>) -> HashMap<String, Id> {
    let mut functions = HashMap::new();
    let mut aliases = HashMap::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Func(func)) => {
                for name in &func.names {
                    _ = functions.entry(name.value.clone()).or_insert(id);
                }
            }
            Node::Command(Command::Call(call))
                if call.args.first().and_then(literal).as_deref() == Some("alias") =>
            {
                for (word_id, word) in tree.words(id).skip(1) {
                    let text = word
                        .parts
                        .first()
                        .and_then(|part| match part {
                            WordPart::Double(_) => Some(leading_text(word)),
                            part => part_literal(part, false),
                        })
                        .unwrap_or_default();
                    if let Some((name, _)) = text.split_once('=') {
                        _ = aliases.entry(name.to_owned()).or_insert(word_id);
                    }
                }
            }
            _ => {}
        }
    }
    aliases.extend(functions);
    aliases
}
