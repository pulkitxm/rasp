mod array;
mod bracket;
mod command;
mod concat;
mod single;
mod subst;
mod tool;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    array::run(lint);
    command::run(lint);
    concat::run(lint);
    single::run(lint);
    subst::run(lint);
}
