use super::super::files;
use super::cond::constant;
use super::words::flag_text;
use super::{Lint, Severity};
use crate::ast::{Assign, Command, Word, WordPart};
use crate::lint::tree::Id;
use crate::lint::words::assign_name;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(_)) => remove(lint, id),
            Node::Assign(assign) => tilde(lint, assign),
            _ => {}
        }
    }
}

fn remove(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let mut words = tree.words(id);
    let name = words.next().and_then(|(_, word)| constant(word));
    if name.is_none_or(|name| name.rsplit('/').next() != Some("rm")) {
        return;
    }
    let args: Vec<(Id, &Word)> = words.collect();
    let recursive = args
        .iter()
        .map(|(_, word)| {
            let mut text = String::new();
            flag_text(&word.parts, &mut text);
            text
        })
        .take_while(|text| text != "--")
        .any(|text| {
            text == "--recursive"
                || (text.starts_with('-')
                    && !text.starts_with("--")
                    && text.contains(['r', 'R', '$']))
        });
    for (id, word) in args {
        if files::is_system_folder(word, recursive) {
            lint.at(
                2114,
                Severity::Warning,
                id,
                "This deletes a directory of the system.",
            );
        }
    }
}

fn tilde(lint: &mut Lint<'_, '_>, assign: &Assign) {
    let (Some("PATH"), Some(name), Some(value), false) = (
        assign_name(assign),
        &assign.name,
        &assign.value,
        assign.append,
    ) else {
        return;
    };
    let quoted = value.parts.iter().any(|part| match part {
        WordPart::Single(single) => single.value.contains('~'),
        WordPart::Double(double) => double
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('~'))),
        _ => false,
    });
    if quoted {
        lint.span(
            2147,
            Severity::Warning,
            (name.pos.offset() as usize, name.end.offset() as usize),
            "A quoted `~` in `PATH` stays as it is. Use `$HOME`.",
        );
    }
}
