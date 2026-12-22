mod quoting;
mod tests_arith;
mod tests_compare;
mod tests_cond;
mod tests_flow;
mod tests_misc;
mod tests_names;
mod tests_status;
mod tests_words;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    tests_arith::run(lint);
    tests_compare::run(lint);
    tests_misc::run(lint);
    tests_words::run(lint);
    tests_status::run(lint);
}
