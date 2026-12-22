mod posix;
mod quoting;

use super::{Header, Lint, Severity};

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    quoting::run(lint);
    posix::run(lint);
}

pub(super) fn shebang(header: &mut Header, line: &str, span: (usize, usize), named: bool) {
    posix::shebang(header, line, span, named);
}
