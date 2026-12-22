mod commands;
mod expr;
mod known;
mod output;
mod pipes;
mod quoting;
mod redirects;
mod status;
mod trap;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    commands::run(lint);
}
