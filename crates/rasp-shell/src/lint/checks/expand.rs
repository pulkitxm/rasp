mod array;
mod bracket;
mod command;
mod concat;
mod flat;
mod glob;
mod home;
mod looped;
mod name;
mod pattern;
mod quoted;
mod redirect;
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
    home::run(lint);
    looped::run(lint);
    name::run(lint);
    pattern::run(lint);
    quoted::run(lint);
    redirect::run(lint);
    search::run(lint);
    single::run(lint);
    subst::run(lint);
    unindexed::run(lint);
}
