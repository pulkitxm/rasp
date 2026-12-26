use std::cell::Cell;
use std::{panic, thread};

use crate::ruby_regex::{note_given_up, take_given_up};

pub(crate) const SHALLOW: usize = 1000;
pub(crate) const DEEP: usize = 12_000;
const LARGE: usize = 1 << 30;

thread_local! {
    static MAX_NESTING: Cell<usize> = const { Cell::new(SHALLOW) };
}

pub(crate) fn max_nesting() -> usize {
    MAX_NESTING.get()
}

pub fn on_large_stack<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    thread::scope(|scope| {
        let thread = thread::Builder::new()
            .stack_size(LARGE)
            .spawn_scoped(
                scope,
                rasp_crash::carried(|| {
                    MAX_NESTING.set(DEEP);
                    let done = work();
                    (done, take_given_up())
                }),
            )
            .ok()?;
        let (done, gave_up) = thread
            .join()
            .unwrap_or_else(|cause| panic::resume_unwind(cause));
        if gave_up {
            note_given_up();
        }
        Some(done)
    })
}
