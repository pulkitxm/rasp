use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

use crate::spare::USUAL_STACK;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    let started = STARTED.get_or_init(|| {
        let most = threads
            .filter(|threads| *threads > 0)
            .unwrap_or_else(usual_threads);
        crate::address_space::has_space_to_work(most, USUAL_STACK)
            .map_err(|error| format!("cannot start the threads that check files: {error}"))?;
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads.unwrap_or_default());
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

fn usual_threads() -> usize {
    let asked = std::env::var("RAYON_NUM_THREADS").ok();
    asked
        .and_then(|threads| threads.parse().ok())
        .filter(|threads| *threads > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(Into::into))
        .unwrap_or(1)
}
