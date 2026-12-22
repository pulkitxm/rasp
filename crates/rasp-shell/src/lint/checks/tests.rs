mod alias;
pub(super) mod arith;
mod compare;
mod cond;
mod depth;
mod first;
mod flow;
mod loops;
mod misc;
mod names;
mod optional;
mod params;
mod paths;
mod status;
mod words;

use super::{Lint, Severity};
pub(super) use cond::{chunk, is_glob};
pub(in crate::lint) use depth::operand_depths;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    arith::run(lint);
    compare::run(lint);
    misc::run(lint);
    words::run(lint);
    status::run(lint);
    alias::run(lint);
    first::run(lint);
    loops::run(lint);
    params::run(lint);
    paths::run(lint);
    optional::run(lint);
}
