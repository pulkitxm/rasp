use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

use crate::spare::USUAL_STACK;

const LARGE_STACK: usize = 64 << 20;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    start_shared(threads)
}

fn start_shared(threads: Option<usize>) -> io::Result<()> {
    let started = STARTED.get_or_init(|| {
        let most = threads
            .filter(|threads| *threads > 0)
            .unwrap_or_else(usual_threads);
        let stacks = crate::Stacks {
            own: USUAL_STACK,
            beside: 0,
        };
        let fit = crate::threads_that_fit(most, stacks)
            .map_err(|error| format!("cannot start the threads that check files: {error}"))?;
        let threads = if fit < most {
            fit
        } else {
            threads.unwrap_or_default()
        };
        let mut pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let is_asked = std::env::var_os("RUST_MIN_STACK").is_some();
        let large = crate::Stacks {
            own: LARGE_STACK,
            beside: 0,
        };
        if !is_asked && crate::all_threads_fit(most, large).is_ok() {
            pool = pool.stack_size(LARGE_STACK);
        }
        match pool.build_global() {
            Err(error) if error.source().is_some() => Err(format!(
                "cannot start the threads that check files: {error}"
            )),
            _ => Ok(()),
        }
    });
    started.clone().map_err(io::Error::other)
}

pub fn has_workers() -> bool {
    start_workers(None).is_ok()
}

pub fn other_threads_have_workers() -> bool {
    start_shared(None).is_ok()
}

fn usual_threads() -> usize {
    let asked = std::env::var("RAYON_NUM_THREADS").ok();
    asked
        .and_then(|threads| threads.parse().ok())
        .filter(|threads| *threads > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(Into::into))
        .unwrap_or(1)
}
