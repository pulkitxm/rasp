use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, scope};

pub const SMALLEST: usize = 64 << 20;
const SIZES: [usize; 2] = [1 << 30, SMALLEST];

pub fn spawn(run: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let run = Arc::new(Mutex::new(Some(run)));
    first_that_starts(|size| {
        let run = Arc::clone(&run);
        let thread = Builder::new().stack_size(size).spawn(move || {
            if let Some(run) = take(&run) {
                run();
            }
        })?;
        drop(thread);
        Ok(())
    })
}

pub fn run<T: Send>(run: impl FnOnce() -> T + Send) -> io::Result<T> {
    let run = Mutex::new(Some(run));
    let result = Mutex::new(None);
    scope(|scope| {
        first_that_starts(|size| {
            let thread = Builder::new().stack_size(size).spawn_scoped(scope, || {
                let value = take(&run).map(|run| run());
                *result.lock().unwrap_or_else(PoisonError::into_inner) = value;
            })?;
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            Ok(())
        })
    })?;
    take(&result).ok_or_else(|| io::Error::other("the thread gave no result"))
}

fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn first_that_starts(mut start: impl FnMut(usize) -> io::Result<()>) -> io::Result<()> {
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
    use std::sync::mpsc;

    use super::{SMALLEST, first_that_starts, run, spawn};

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
        let (send, receive) = mpsc::channel();
        spawn(move || send.send(deep(levels)).unwrap()).unwrap();
        assert_eq!(receive.recv().unwrap(), levels);
    }

    #[test]
    fn a_smaller_stack_is_tried_when_the_large_one_is_refused() {
        let mut sizes = Vec::new();
        let result = first_that_starts(|size| {
            sizes.push(size);
            if size > SMALLEST {
                Err(std::io::Error::other("refused"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_ok());
        assert_eq!(sizes, [1 << 30, SMALLEST]);
        assert!(first_that_starts(|_| Err(std::io::Error::other("refused"))).is_err());
    }
}
