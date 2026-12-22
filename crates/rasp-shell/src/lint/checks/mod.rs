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
mod tests_arith;
mod tests_compare;
mod tests_cond;
mod tests_flow;
mod tests_misc;
mod tests_names;
mod tests_status;
mod tests_words;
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
    tests_arith::run(lint);
    tests_compare::run(lint);
    tests_misc::run(lint);
    tests_words::run(lint);
    tests_status::run(lint);
    commands::run(lint);
    printed::run(lint);
    posix::run(lint);
    expand::run(lint);
    tests::run(lint);
}

pub(super) fn shebang(header: &mut Header, line: &str, span: (usize, usize), named: bool) {
    posix::shebang(header, line, span, named);
}
