use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::{has_too_many_open_files, platform};

struct Patience {
    once_spent: u64,
    left: AtomicU64,
    rest: Duration,
    last_in_vain: Mutex<Option<Instant>>,
}

const REST: Duration = Duration::from_secs(10);
const LONGEST: u64 = 10_000;
const LONGEST_PAUSE: Duration = Duration::from_millis(100);

static UNTIL_A_FILE_IS_FREE: Patience = Patience::new(LONGEST, 1000);
static UNTIL_A_PROGRAM_STARTS: Patience = Patience::new(LONGEST, 0);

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
    const fn new(longest: u64, once_spent: u64) -> Self {
        Self {
            once_spent,
            left: AtomicU64::new(longest),
            rest: REST,
            last_in_vain: Mutex::new(None),
        }
    }

    fn open<T>(&self, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        let mut waits = None;
        let mut pause = Duration::from_millis(1);
        loop {
            match open() {
                Err(error) if has_too_many_open_files(&error) => {
                    let left = self.left();
                    let (started, first, _) =
                        waits.get_or_insert_with(|| (Instant::now(), left, Waits::start()));
                    if started.elapsed() >= Duration::from_millis(left) {
                        self.waited_in_vain(*first);
                        return Err(error);
                    }
                    std::thread::sleep(pause);
                    pause = LONGEST_PAUSE.min(pause * 2);
                }
                done => {
                    if waits.is_some() {
                        _ = self.left.fetch_max(self.once_spent, Ordering::Relaxed);
                    }
                    return done;
                }
            }
        }
    }

    fn left(&self) -> u64 {
        let left = self.left.load(Ordering::Relaxed);
        if left >= self.once_spent {
            return left;
        }
        let last = *self
            .last_in_vain
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if last.is_some_and(|last| last.elapsed() < self.rest) {
            return left;
        }
        _ = self.left.fetch_max(self.once_spent, Ordering::Relaxed);
        self.once_spent
    }

    fn waited_in_vain(&self, left: u64) {
        *self
            .last_in_vain
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let less = self.once_spent.min(left.div_euclid(2));
        let (is_set, is_not) = (Ordering::Relaxed, Ordering::Relaxed);
        _ = self.left.compare_exchange(left, less, is_set, is_not);
    }
}

pub fn once_a_file_is_free<T>(open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    UNTIL_A_FILE_IS_FREE.open(open)
}

pub fn once_let_go<T>(path: &Path, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    crate::reads::note_read(path);
    once_a_file_is_free(|| platform::once_let_go(path, &mut open))
}

pub fn once_a_program_can_start<T>(start: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    UNTIL_A_PROGRAM_STARTS.open(start)
}

pub fn refusal(error: &io::Error) -> Option<io::Error> {
    passes(error, has_too_many_open_files)
}

pub fn may_pass(error: &io::Error) -> Option<io::Error> {
    passes(error, |error| {
        has_too_many_open_files(error) || platform::is_in_use(error)
    })
}

fn passes(error: &io::Error, is_passing: impl Fn(&io::Error) -> bool) -> Option<io::Error> {
    let error = innermost(error);
    let code = error.raw_os_error()?;
    is_passing(error).then(|| io::Error::from_raw_os_error(code))
}

pub fn refusal_in_text(text: &str) -> Option<io::Error> {
    platform::refusals().find(|refused| text.contains(&refused.to_string()))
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
        let patience = super::Patience::new(200, 0);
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
    fn waits_for_files_that_never_get_free_do_not_add_up() {
        let patience = super::Patience::new(200, 100);
        let in_vain = || patience.open(|| -> io::Result<()> { Err(Errno::EMFILE.into()) });
        let mut waited = 0;
        for _ in 0..500 {
            let started = Instant::now();
            assert!(in_vain().is_err());
            waited += usize::from(started.elapsed() >= Duration::from_millis(25));
        }
        assert!(waited < 100, "{waited} of 500 files were waited for");
    }

    #[test]
    fn a_file_that_got_free_is_waited_for_again() {
        let patience = super::Patience::new(20, 10);
        for left in [10, 5] {
            assert!(
                patience
                    .open(|| -> io::Result<()> { Err(Errno::EMFILE.into()) })
                    .is_err()
            );
            assert_eq!(patience.left.load(super::Ordering::Relaxed), left);
        }
        let patience = super::Patience {
            once_spent: 60_000,
            left: 30_000.into(),
            rest: super::REST,
            last_in_vain: Some(Instant::now()).into(),
        };
        let mut is_first = true;
        let read = patience.open(|| {
            if std::mem::take(&mut is_first) {
                Err(Errno::EMFILE.into())
            } else {
                Ok("text")
            }
        });
        assert_eq!(read.unwrap(), "text");
        assert_eq!(patience.left.load(super::Ordering::Relaxed), 60_000);
    }

    #[test]
    fn waits_for_file_after_file_never_add_up() {
        let patience = super::Patience::new(super::LONGEST, super::UNTIL_A_FILE_IS_FREE.once_spent);
        let mut waits = (0..100_000).map(|_| {
            let left = patience.left();
            patience.waited_in_vain(left);
            left
        });
        assert_eq!([waits.next(), waits.next()], [Some(10_000), Some(1000)]);
        let more: u64 = waits.sum();
        assert!(more < 1000, "{more} more milliseconds");
    }

    #[test]
    fn a_file_that_got_free_after_a_wait_makes_the_next_wait_long_again() {
        let patience = super::Patience::new(400, 400);
        let refused = || -> io::Result<()> { Err(Errno::EMFILE.into()) };
        for _ in 0..2 {
            drop(patience.open(refused).unwrap_err());
        }
        assert_eq!(patience.left.load(super::Ordering::Relaxed), 100);
        let mut tries = 0;
        let read = patience.open(|| {
            tries += 1;
            if tries == 1 { refused() } else { Ok(()) }
        });
        read.unwrap();
        assert_eq!(patience.left.load(super::Ordering::Relaxed), 400);
    }

    #[test]
    fn a_run_that_goes_on_after_waits_in_vain_waits_again_after_a_rest() {
        let opened_after = |rest: Duration| {
            let patience = super::Patience {
                once_spent: 60_000,
                left: 0.into(),
                rest,
                last_in_vain: Some(Instant::now()).into(),
            };
            std::thread::sleep(Duration::from_millis(60));
            let mut refused = 0;
            let read = patience.open(|| {
                refused += 1;
                if refused < 3 {
                    Err(Errno::EMFILE.into())
                } else {
                    Ok("text")
                }
            });
            read.ok()
        };
        assert_eq!(opened_after(Duration::from_millis(50)), Some("text"));
        assert_eq!(opened_after(Duration::from_hours(1)), None);
    }
}
