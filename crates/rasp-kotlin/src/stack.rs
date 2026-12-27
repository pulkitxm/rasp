use std::cell::Cell;
use std::io::{Error, Result};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};

const STACK_SIZE: usize = 256 << 20;

type Job = Box<dyn FnOnce() + Send>;

static IDLE: Mutex<Vec<Sender<Job>>> = Mutex::new(Vec::new());

thread_local! {
    static RELEASED: Cell<bool> = const { Cell::new(false) };
}

pub fn release() {
    RELEASED.set(true);
}

fn idle() -> std::sync::MutexGuard<'static, Vec<Sender<Job>>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn start() -> Result<Sender<Job>> {
    let (sender, jobs) = channel::<Job>();
    std::thread::Builder::new()
        .name("kotlin".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || jobs.into_iter().for_each(|job| job()))?;
    Ok(sender)
}

pub fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    let waiting = idle().pop();
    let worker = match waiting {
        Some(worker) => worker,
        None => start()?,
    };
    let (done, result) = channel();
    let under_way = rasp_crash::current();
    let job = Box::new(move || {
        let _working = rasp_crash::carry_on(under_way);
        let outcome = catch_unwind(AssertUnwindSafe(work));
        _ = done.send((outcome, RELEASED.get()));
    });
    worker
        .send(job)
        .map_err(|error| Error::other(error.to_string()))?;
    let (outcome, is_released) = result.recv().map_err(Error::other)?;
    if !is_released {
        idle().push(worker);
    }
    outcome.map_or_else(|panic| resume_unwind(panic), Ok)
}

#[cfg(test)]
mod tests {
    use super::{release, run};

    fn worker() -> std::thread::ThreadId {
        run(|| std::thread::current().id()).unwrap()
    }

    #[test]
    #[should_panic(expected = "a crash")]
    fn a_crash_is_not_hidden() {
        run(|| assert!(std::hint::black_box(false), "a crash")).unwrap();
    }

    fn depth(level: usize) -> usize {
        let frame = std::hint::black_box([level; 1024]);
        if level == 0 {
            return 0;
        }
        depth(level - 1) + usize::from(frame.contains(&level))
    }

    #[test]
    fn the_formatter_has_a_large_stack() {
        assert_eq!(run(|| depth(8000)).unwrap(), 8000);
    }

    #[test]
    fn a_thread_that_needed_much_stack_is_not_used_again() {
        let started: std::collections::HashSet<_> = (0..50)
            .map(|_| {
                run(|| {
                    release();
                    std::thread::current().id()
                })
                .unwrap()
            })
            .collect();
        assert_eq!(started.len(), 50);
    }

    #[test]
    fn a_thread_is_used_again() {
        let started: std::collections::HashSet<_> = (0..200).map(|_| worker()).collect();
        assert!(started.len() < 20, "{}", started.len());
    }
}
