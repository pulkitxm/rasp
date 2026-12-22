mod calls;
mod commands;
mod embedded;
mod expr;
mod files;
mod known;
mod loops;
mod output;
mod pipes;
mod printed;
mod quoting;
mod redirects;
mod shared;
mod status;
mod trap;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    commands::run(lint);
    embedded::run(lint);
    printed::run(lint);
}
