pub(super) mod array;
mod bracket;
mod class;
mod command;
pub(super) mod concat;
mod flat;
mod glob;
mod home;
mod looped;
mod missing;
pub(super) mod name;
mod passed;
mod pattern;
mod quoted;
mod redirect;
mod search;
mod single;
mod subst;
mod tool;
mod unindexed;
mod values;

pub(in crate::lint) use values::keyed_arrays;

pub(super) use flat::{glob_spans, may_match_files};
pub(super) use search::pattern_place;

use super::super::tree::{Id, Tree};
use super::{Lint, Severity};
use crate::ast::Command;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    array::run(lint);
    class::run(lint);
    command::run(lint);
    concat::run(lint);
    glob::run(lint);
    home::run(lint);
    looped::run(lint);
    missing::run(lint);
    name::run(lint);
    passed::run(lint);
    pattern::run(lint);
    quoted::run(lint);
    redirect::run(lint);
    search::run(lint);
    single::run(lint);
    subst::run(lint);
    unindexed::run(lint);
    values::run(lint);
}

fn mark(
    lint: &mut Lint<'_, '_>,
    code: u16,
    severity: Severity,
    id: Id,
    message: impl Into<String>,
) {
    let span = word_span(lint.tree, id);
    lint.span(code, severity, span, message);
}

fn word_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, stop) = tree.span(id);
    if !matches!(tree.node(id), Node::Word(_)) {
        return (start, stop);
    }
    let named = tree.parent(id).is_some_and(|parent| {
        matches!(tree.node(parent), Node::Command(Command::Call(_)))
            && tree
                .words(parent)
                .next()
                .is_some_and(|(word, _)| word == id)
    });
    let mut chars = tree.text((start, stop)).chars();
    let skipped = named
        && chars.next() == Some('\\')
        && chars
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'));
    (start + usize::from(skipped), flat::continued(tree, stop))
}

fn continues(tree: &Tree<'_>, id: Id) -> bool {
    let stop = tree.span(id).1;
    flat::continued(tree, stop) != stop
}
