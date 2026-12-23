use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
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

fn start() -> std::io::Result<Sender<Job>> {
    let (sender, jobs) = channel::<Job>();
    std::thread::Builder::new()
        .name("kotlin".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || jobs.into_iter().for_each(|job| job()))?;
    Ok(sender)
}

pub fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let waiting = idle().pop();
    let worker = match waiting {
        Some(worker) => worker,
        None => start().map_err(|error| error.to_string())?,
    };
    let (done, result) = channel();
    let job = Box::new(move || {
        let outcome = catch_unwind(AssertUnwindSafe(work));
        _ = done.send((outcome, RELEASED.get()));
    });
    let stopped = || "The formatter stopped unexpectedly".to_owned();
    worker.send(job).map_err(|_| stopped())?;
    let (outcome, is_released) = result.recv().map_err(|_| stopped())?;
    if !is_released {
        idle().push(worker);
    }
    outcome.map_err(|_| stopped())
}

#[cfg(test)]
mod tests {
    use super::{release, run};

    fn worker() -> std::thread::ThreadId {
        run(|| std::thread::current().id()).unwrap()
    }

    #[test]
    fn a_panic_is_an_error_and_the_next_file_is_done() {
        let result: Result<(), String> = run(|| std::panic::resume_unwind(Box::new("a")));
        assert_eq!(result.unwrap_err(), "The formatter stopped unexpectedly");
        assert_eq!(run(|| 1), Ok(1));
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
