mod array;
mod bracket;
mod command;
mod concat;
mod flat;
mod glob;
mod pattern;
mod quoted;
mod search;
mod single;
mod subst;
mod tool;
mod unindexed;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    array::run(lint);
    command::run(lint);
    concat::run(lint);
    glob::run(lint);
    pattern::run(lint);
    quoted::run(lint);
    search::run(lint);
    single::run(lint);
    subst::run(lint);
    unindexed::run(lint);
}
