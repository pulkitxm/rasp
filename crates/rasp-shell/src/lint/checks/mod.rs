mod arguments;
mod arith;
mod calls;
mod cases;
mod checked;
pub(super) mod commands;
mod cond;
mod expand;
mod expr;
mod feed;
mod files;
mod ignored;
mod known;
mod loops;
mod masked;
mod nested;
mod optional;
mod order;
mod output;
mod pipes;
mod posix;
mod printed;
mod quoting;
mod rare;
mod reach;
mod redirects;
mod search;
mod settled;
mod shapes;
mod shared;
mod status;
mod streams;
mod subshells;
mod tests;
mod trap;
mod unread;
mod variables;
mod wording;

use super::{Header, Lint, Severity};
pub(super) use expand::keyed_arrays;
pub(super) use subshells::last_stays;
pub(super) use tests::operand_depths;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    arguments::run(lint);
    masked::run(lint);
    quoting::run(lint);
    rare::run(lint);
    reach::run(lint);
    variables::run(lint);
    commands::run(lint);
    posix::run(lint);
    expand::run(lint);
    tests::run(lint);
    optional::run(lint);
    ignored::run(lint);
    checked::run(lint);
}

pub(super) fn shebang(header: &mut Header, line: &str, span: (usize, usize), named: bool) {
    posix::shebang(header, line, span, named);
}
