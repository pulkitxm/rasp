use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, scope};

use rayon::{ThreadBuilder, ThreadPool, ThreadPoolBuildError, ThreadPoolBuilder};

pub const SMALLEST: usize = 64 << 20;
const SIZES: [usize; 2] = [1 << 30, SMALLEST];

pub fn pool(threads: usize) -> Result<ThreadPool, ThreadPoolBuildError> {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .spawn_handler(start)
        .build()
}

pub fn global_pool(threads: usize) -> Result<(), ThreadPoolBuildError> {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .spawn_handler(start)
        .build_global()
}

fn start(thread: ThreadBuilder) -> io::Result<()> {
    let thread = Arc::new(Mutex::new(Some(thread)));
    first_that_starts(&mut |size| {
        let thread = Arc::clone(&thread);
        drop(Builder::new().stack_size(size).spawn(move || {
            if let Some(thread) = take(&thread) {
                thread.run();
            }
        })?);
        Ok(())
    })
}

pub fn run<T: Send>(run: impl FnOnce() -> T + Send) -> io::Result<T> {
    let mut run = Some(run);
    let mut result = None;
    run_once(&mut || result = run.take().map(|run| run()))?;
    result.ok_or_else(|| io::Error::other("the thread gave no result"))
}

fn run_once(run: &mut (dyn FnMut() + Send)) -> io::Result<()> {
    let run = Mutex::new(run);
    scope(|scope| {
        first_that_starts(&mut |size| {
            Builder::new()
                .stack_size(size)
                .spawn_scoped(scope, || {
                    run.lock().unwrap_or_else(PoisonError::into_inner)();
                })?
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            Ok(())
        })
    })
}

fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn first_that_starts(start: &mut dyn FnMut(usize) -> io::Result<()>) -> io::Result<()> {
    let mut result = Ok(());
    for size in SIZES {
        result = start(size);
        if result.is_ok() {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{SMALLEST, first_that_starts, pool, run};

    fn deep(levels: usize) -> usize {
        let used = std::hint::black_box([levels; 64]);
        if levels == 0 {
            0
        } else {
            1 + deep(levels - 1) + used.len() - 64
        }
    }

    #[test]
    fn code_that_needs_more_than_the_smallest_stack_runs() {
        let levels = SMALLEST / 256;
        assert_eq!(run(move || deep(levels)).unwrap(), levels);
        let pool = pool(2).unwrap();
        assert_eq!(pool.current_num_threads(), 2);
        assert_eq!(pool.install(|| deep(levels)), levels);
    }

    #[test]
    fn a_smaller_stack_is_tried_when_the_large_one_is_refused() {
        let mut sizes = Vec::new();
        let result = first_that_starts(&mut |size| {
            sizes.push(size);
            if size > SMALLEST {
                Err(std::io::Error::other("refused"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_ok());
        assert_eq!(sizes, [1 << 30, SMALLEST]);
        assert!(first_that_starts(&mut |_| Err(std::io::Error::other("refused"))).is_err());
    }
}
