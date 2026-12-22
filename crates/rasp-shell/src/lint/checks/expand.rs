mod array;
mod bracket;
mod class;
mod command;
mod concat;
mod flat;
mod glob;
mod home;
mod looped;
mod missing;
mod name;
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

use super::{Lint, Severity};
pub(super) use array::indexed_all;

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
