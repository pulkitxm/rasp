use std::io;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::has_too_many_open_files;

struct Patience {
    longest: Duration,
    once_spent: Duration,
    given_up: AtomicU32,
}

const LONGEST: Duration = Duration::from_secs(10);
const LONGEST_PAUSE: Duration = Duration::from_millis(100);
const HALVINGS: u32 = 10;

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
            given_up: AtomicU32::new(0),
        }
    }

    fn longest_after(&self, given_up: u32) -> Duration {
        let Some(again) = given_up.checked_sub(1) else {
            return self.longest;
        };
        if again < HALVINGS {
            self.once_spent / (1 << again)
        } else {
            Duration::ZERO
        }
    }

    fn open<T>(&self, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        let mut waits = None;
        let mut pause = Duration::from_millis(1);
        loop {
            match open() {
                Err(error) if has_too_many_open_files(&error) => {
                    let given_up = self.given_up.load(Ordering::Relaxed);
                    let (started, before, _) =
                        waits.get_or_insert_with(|| (Instant::now(), given_up, Waits::start()));
                    if started.elapsed() >= self.longest_after(given_up) {
                        let more = before.saturating_add(1);
                        _ = self.given_up.compare_exchange(
                            *before,
                            more,
                            Ordering::Relaxed,
                            Ordering::Relaxed,
                        );
                        return Err(error);
                    }
                    std::thread::sleep(pause);
                    pause = LONGEST_PAUSE.min(pause * 2);
                }
                done => {
                    if waits.is_some() {
                        _ = self.given_up.fetch_min(1, Ordering::Relaxed);
                    }
                    return done;
                }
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
    let code = error.raw_os_error()?;
    has_too_many_open_files(error).then(|| io::Error::from_raw_os_error(code))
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

    #[test]
    fn waits_for_file_after_file_never_add_up() {
        let patience = &super::UNTIL_A_FILE_IS_FREE;
        assert_eq!(patience.longest_after(1), Duration::from_secs(1));
        let all: Duration = (0..100_000).map(|at| patience.longest_after(at)).sum();
        assert!(all < super::LONGEST + Duration::from_secs(2), "{all:?}");
    }

    #[test]
    fn a_file_that_got_free_after_a_wait_makes_the_next_wait_long_again() {
        let patience = super::Patience::new(Duration::ZERO, Duration::from_millis(400));
        let refused = || -> io::Result<()> { Err(Errno::EMFILE.into()) };
        for _ in 0..3 {
            drop(patience.open(refused).unwrap_err());
        }
        let left = patience.longest_after(patience.given_up.load(super::Ordering::Relaxed));
        assert_eq!(left, Duration::from_millis(100));
        let mut tries = 0;
        let read = patience.open(|| {
            tries += 1;
            if tries == 1 { refused() } else { Ok(()) }
        });
        read.unwrap();
        let left = patience.longest_after(patience.given_up.load(super::Ordering::Relaxed));
        assert_eq!(left, Duration::from_millis(400));
    }
}
