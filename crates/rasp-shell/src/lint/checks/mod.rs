mod arguments;
mod calls;
mod cases;
mod commands;
mod expand;
mod expr;
mod feed;
mod files;
mod known;
mod loops;
mod masked;
mod order;
mod output;
mod pipes;
mod posix;
mod printed;
mod quoting;
mod reach;
mod redirects;
mod shapes;
mod shared;
mod status;
mod subshells;
mod tests;
mod trap;
mod unread;
mod variables;

use super::{Header, Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    arguments::run(lint);
    masked::run(lint);
    quoting::run(lint);
    reach::run(lint);
    variables::run(lint);
    commands::run(lint);
    printed::run(lint);
    posix::run(lint);
    expand::run(lint);
    tests::run(lint);
}

pub(super) fn shebang(header: &mut Header, line: &str, span: (usize, usize), named: bool) {
    posix::shebang(header, line, span, named);
}
