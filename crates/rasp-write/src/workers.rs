use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

use crate::stack;

const MOST: usize = 64;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    let started = STARTED.get_or_init(|| {
        start(threads)
            .map_err(|error| format!("cannot start the threads that check files: {error}"))
    });
    started.clone().map_err(io::Error::other)
}

fn start(threads: Option<usize>) -> io::Result<()> {
    let (threads, stack) = stack::start(worker_threads(threads), |threads, stack| {
        stack::probe(threads, stack).map(|()| (threads, stack))
    })?;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(stack);
    match pool.build_global() {
        Err(error) if error.source().is_some() => Err(io::Error::other(error)),
        _ => Ok(()),
    }
}

#[must_use]
pub fn worker_threads(asked: Option<usize>) -> usize {
    threads_asked_for(asked, std::env::var("RAYON_NUM_THREADS").ok())
}

fn threads_asked_for(asked: Option<usize>, environment: Option<String>) -> usize {
    asked
        .or_else(|| environment?.parse().ok())
        .filter(|threads| *threads > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(Into::into))
        .unwrap_or(1)
        .min(MOST)
}

#[cfg(test)]
mod tests {
    #[test]
    fn worker_threads_follow_the_flag_then_the_environment_up_to_64() {
        let cores = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(64);
        for (flag, environment, threads) in [
            (Some(2), Some("3"), 2),
            (None, Some("3"), 3),
            (Some(1000), None, 64),
            (None, Some("1000"), 64),
            (None, Some("0"), cores),
            (None, Some("many"), cores),
            (None, None, cores),
        ] {
            let environment = environment.map(str::to_owned);
            assert_eq!(
                super::threads_asked_for(flag, environment),
                threads,
                "{flag:?}"
            );
        }
    }
}
