use super::super::super::tree::{Id, Tree};
use super::super::super::words::{literal, part_literal};
use super::flat::searched_text;
use super::tool::{base, invoked};
use super::{Lint, Severity, mark, word_span};
use crate::ast::{Command, Word, WordPart};
use crate::lint::names;
use crate::lint::words::leading_text;
use crate::walk::Node;
use std::collections::HashMap;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut used = Vec::new();
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id)
            && let Some((program, at)) = passed(&call.args)
            && let Some((word_id, word)) = tree.words(id).nth(at)
            && word
                .parts
                .iter()
                .all(|part| matches!(part, WordPart::Lit(_)))
            && let Some(name) = literal(word)
        {
            used.push((word_id, name, program));
        }
    }
    if used.is_empty() {
        return;
    }
    let defined = definitions(tree);
    for (word, name, program) in used {
        let Some(place) = defined.get(name.as_ref()) else {
            continue;
        };
        mark(
            lint,
            2033,
            Severity::Warning,
            word,
            format!("Another program cannot run the shell function or alias `{name}`."),
        );
        let (row, _) = tree.position(tree.span(word).0);
        lint.span(
            2032,
            Severity::Info,
            definition_span(tree, *place),
            format!("Line {row} gives `{name}` to `{program}`, which cannot run it."),
        );
    }
}

fn definition_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    if matches!(tree.node(id), Node::Command(_)) {
        tree.function(id)
    } else {
        word_span(tree, id)
    }
}

fn passed(args: &[Word]) -> Option<(String, usize)> {
    let start = invoked(args)?;
    let name = args.get(start).and_then(literal)?;
    let name = base(&name).to_owned();
    let nth = match name.as_str() {
        name if names::RUNS_ARGUMENTS.contains(&name) => 0,
        "ssh" | "timeout" => 1,
        "find" => {
            return args
                .iter()
                .position(|word| {
                    literal(word).is_some_and(|text| names::FIND_RUNS.contains(&text.as_ref()))
                })
                .map(|at| (name, at + 1));
        }
        _ => return None,
    };
    args.iter()
        .enumerate()
        .skip(start + 1)
        .skip_while(|(_, word)| {
            searched_text(word)
                .trim_start_matches('\0')
                .starts_with('-')
        })
        .nth(nth)
        .map(|(at, _)| (name, at))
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
                            part => part_literal(part, false).map(String::from),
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
