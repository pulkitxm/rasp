mod quoting;
mod reach;
mod variables;

use super::{Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    reach::run(lint);
    variables::run(lint);
}
