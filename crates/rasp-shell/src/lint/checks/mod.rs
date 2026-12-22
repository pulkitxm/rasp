mod arith;
mod calls;
mod cases;
mod commands;
mod cond;
mod expr;
mod feed;
mod files;
mod known;
mod loops;
mod nested;
mod order;
mod output;
mod pipes;
mod printed;
mod quoting;
mod redirects;
mod search;
mod shapes;
mod shared;
mod status;
mod streams;
mod trap;
mod unread;
mod wording;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    commands::run(lint);
    printed::run(lint);
}
