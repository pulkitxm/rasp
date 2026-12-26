use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

use crate::spare::USUAL_STACK;

const LARGE_STACK: usize = 64 << 20;
const SHARE_FOR_STACKS: usize = 4;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    let started = STARTED.get_or_init(|| {
        let most = threads
            .filter(|threads| *threads > 0)
            .unwrap_or_else(usual_threads);
        crate::has_space_for(most, USUAL_STACK)
            .map_err(|error| format!("cannot start the threads that check files: {error}"))?;
        let mut pool = rayon::ThreadPoolBuilder::new().num_threads(threads.unwrap_or_default());
        if std::env::var_os("RUST_MIN_STACK").is_none()
            && crate::has_space_for(most.saturating_mul(SHARE_FOR_STACKS), LARGE_STACK).is_ok()
        {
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

fn usual_threads() -> usize {
    let asked = std::env::var("RAYON_NUM_THREADS").ok();
    asked
        .and_then(|threads| threads.parse().ok())
        .filter(|threads| *threads > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(Into::into))
        .unwrap_or(1)
}
