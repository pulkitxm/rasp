use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

use crate::stack;

const MAX_THREADS: usize = 64;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    start_shared(threads)
}

fn start_shared(threads: Option<usize>) -> io::Result<()> {
    let started = STARTED.get_or_init(|| {
        start(threads.unwrap_or_else(threads_of_the_environment))
            .map_err(|error| format!("cannot start the threads that check files: {error}"))
    });
    started.clone().map_err(io::Error::other)
}

pub fn has_workers() -> bool {
    start_workers(None).is_ok()
}

pub fn other_threads_have_workers() -> bool {
    start_shared(None).is_ok()
}

fn threads_of_the_environment() -> usize {
    std::env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or_default()
}

fn asked_stack() -> usize {
    std::env::var("RUST_MIN_STACK")
        .ok()
        .and_then(|bytes| bytes.parse().ok())
        .unwrap_or_default()
}

fn start(threads: usize) -> Result<(), String> {
    let threads = stack::threads_or_cores(threads).min(MAX_THREADS);
    let asked = asked_stack();
    let (threads, stack) = stack::start_that_fit(threads, 0, |threads, stack| {
        stack::probe(threads, stack).map(|()| (threads, stack))
    })
    .map_err(|error| error.to_string())?;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(stack.max(asked));
    pool.build_global()
        .or_else(|error| error.source().map_or(Ok(()), |_| Err(error.to_string())))
}
