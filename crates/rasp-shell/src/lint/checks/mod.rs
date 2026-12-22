mod arguments;
mod masked;
mod quoting;
mod reach;
mod subshells;
mod variables;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    arguments::run(lint);
    masked::run(lint);
    quoting::run(lint);
    reach::run(lint);
    variables::run(lint);
}
