mod calls;
mod cases;
mod commands;
mod expr;
mod feed;
mod files;
mod known;
mod loops;
mod order;
mod output;
mod pipes;
mod printed;
mod quoting;
mod redirects;
mod shapes;
mod shared;
mod status;
mod trap;
mod unread;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    commands::run(lint);
    printed::run(lint);
}
