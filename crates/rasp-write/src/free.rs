use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::has_too_many_open_files;

struct Patience {
    longest: Duration,
    once_spent: Duration,
    is_spent: AtomicBool,
}

const LONGEST: Duration = Duration::from_secs(10);
const LONGEST_PAUSE: Duration = Duration::from_millis(100);

static UNTIL_A_FILE_IS_FREE: Patience = Patience::new(LONGEST, Duration::from_secs(1));
static UNTIL_A_PROGRAM_STARTS: Patience = Patience::new(LONGEST, Duration::ZERO);

static WAITING: AtomicUsize = AtomicUsize::new(0);

struct Waits;

impl Waits {
    fn start() -> Self {
        _ = WAITING.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        _ = WAITING.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(crate) fn let_the_waiting_go_first() {
    let mut left = LONGEST_PAUSE * 2;
    while WAITING.load(Ordering::Relaxed) > 0 && !left.is_zero() {
        let pause = Duration::from_millis(1);
        std::thread::sleep(pause);
        left = left.saturating_sub(pause);
    }
}

impl Patience {
    const fn new(longest: Duration, once_spent: Duration) -> Self {
        Self {
            longest,
            once_spent,
            is_spent: AtomicBool::new(false),
        }
    }

    fn open<T>(&self, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        let mut waits = None;
        let mut pause = Duration::from_millis(1);
        loop {
            match open() {
                Err(error) if has_too_many_open_files(&error) => {
                    let longest = if self.is_spent.load(Ordering::Relaxed) {
                        self.once_spent
                    } else {
                        self.longest
                    };
                    let (started, _) =
                        waits.get_or_insert_with(|| (Instant::now(), Waits::start()));
                    if started.elapsed() >= longest {
                        self.is_spent.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                    std::thread::sleep(pause);
                    pause = LONGEST_PAUSE.min(pause * 2);
                }
                done => return done,
            }
        }
    }
}

pub fn once_a_file_is_free<T>(open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    UNTIL_A_FILE_IS_FREE.open(open)
}

pub fn once_a_program_can_start<T>(start: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    UNTIL_A_PROGRAM_STARTS.open(start)
}

pub fn refusal(error: &io::Error) -> Option<io::Error> {
    let error = innermost(error);
    let code = error.raw_os_error()?;
    has_too_many_open_files(error).then(|| io::Error::from_raw_os_error(code))
}

pub fn refusal_in_text(text: &str) -> Option<io::Error> {
    refusals().find(|refused| text.contains(&refused.to_string()))
}

#[cfg(unix)]
fn refusals() -> impl Iterator<Item = io::Error> {
    use nix::errno::Errno;
    [Errno::EMFILE, Errno::ENFILE]
        .into_iter()
        .map(io::Error::from)
}

#[cfg(not(unix))]
fn refusals() -> impl Iterator<Item = io::Error> {
    std::iter::empty()
}

pub(crate) fn innermost(error: &io::Error) -> &io::Error {
    let mut inner = error
        .get_ref()
        .map(|error| error as &(dyn std::error::Error + 'static));
    while let Some(error) = inner {
        if let Some(error) = error.downcast_ref::<io::Error>() {
            return innermost(error);
        }
        inner = error.source();
    }
    error
}

pub fn refusal_in_walk(error: &ignore::Error) -> Option<io::Error> {
    match error {
        ignore::Error::Partial(errors) => errors.iter().find_map(refusal_in_walk),
        error => error.io_error().and_then(refusal),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::io;
    use std::time::{Duration, Instant};

    use nix::errno::Errno;

    #[test]
    fn a_file_is_waited_for_longer_than_a_slow_start_of_a_helper() {
        let started = Instant::now();
        let read = super::once_a_file_is_free(|| {
            if started.elapsed() < Duration::from_secs(2) {
                Err(Errno::EMFILE.into())
            } else {
                Ok("text")
            }
        });
        assert_eq!(read.unwrap(), "text");
    }

    #[test]
    fn a_fix_lets_those_that_wait_for_a_file_go_first() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        std::fs::write(&path, "old").unwrap();
        let waits = super::Waits::start();
        let started = Instant::now();
        let writers = crate::Writers::default();
        writers.update(&path, "old", "new");
        assert!(writers.finish().is_empty());
        assert!(started.elapsed() > super::LONGEST_PAUSE);
        drop(waits);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn files_that_never_get_free_are_waited_for_once() {
        let patience = super::Patience::new(Duration::from_millis(200), Duration::ZERO);
        let waits = || {
            let mut tries = 0;
            let read = patience.open(|| -> io::Result<()> {
                tries += 1;
                Err(Errno::EMFILE.into())
            });
            assert!(crate::has_too_many_open_files(&read.unwrap_err()));
            tries > 1
        };
        assert_eq!([waits(), waits(), waits()], [true, false, false]);
    }
}
