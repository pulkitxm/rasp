use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

pub(crate) const ACCESS_DENIED: i32 = 5;
const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;
const UNABLE_TO_REMOVE_REPLACED: i32 = 1175;
const UNABLE_TO_MOVE_REPLACEMENT: i32 = 1176;
const USER_MAPPED_FILE: i32 = 1224;

pub(crate) const BUSY: [i32; 5] = [
    SHARING_VIOLATION,
    LOCK_VIOLATION,
    UNABLE_TO_REMOVE_REPLACED,
    UNABLE_TO_MOVE_REPLACEMENT,
    USER_MAPPED_FILE,
];

pub(crate) const WAITS: [Duration; 5] = [
    Duration::from_millis(10),
    Duration::from_millis(20),
    Duration::from_millis(40),
    Duration::from_millis(80),
    Duration::from_millis(160),
];

const MOST_IN_VAIN: Duration = Duration::from_millis(1240);
const REST: Duration = Duration::from_secs(10);

static REPLACING: RwLock<()> = RwLock::new(());
static BEGUN: AtomicUsize = AtomicUsize::new(0);
static ENDED: AtomicUsize = AtomicUsize::new(0);
static MOVING: Mutex<Vec<OsString>> = Mutex::new(Vec::new());
static MOVED: Condvar = Condvar::new();

pub(crate) fn is_busy(code: i32) -> bool {
    BUSY.contains(&code)
}

pub(crate) fn is_busy_or_denied(code: i32) -> bool {
    is_busy(code) || code == ACCESS_DENIED
}

pub(crate) fn insist<T>(
    may_pass: impl Fn(i32) -> bool,
    act: impl Fn() -> io::Result<T>,
) -> io::Result<T> {
    for wait in WAITS {
        match act() {
            Err(error) if error.raw_os_error().is_some_and(&may_pass) => std::thread::sleep(wait),
            done => return done,
        }
    }
    act()
}

pub(crate) fn rename_over(rename: impl Fn() -> io::Result<()>) -> io::Result<()> {
    insist(is_busy_or_denied, || replacing(&rename))
}

pub(crate) fn is_locked(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(is_busy)
}

pub(crate) fn replacing<T>(replace: impl FnOnce() -> T) -> T {
    let _replacing = REPLACING.read().unwrap_or_else(PoisonError::into_inner);
    _ = BEGUN.fetch_add(1, Ordering::SeqCst);
    let replaced = replace();
    _ = ENDED.fetch_add(1, Ordering::SeqCst);
    replaced
}

struct Moving(OsString);

impl Drop for Moving {
    fn drop(&mut self) {
        let mut names = names_that_move();
        if let Some(at) = names.iter().position(|name| *name == self.0) {
            drop(names.swap_remove(at));
        }
        drop(names);
        MOVED.notify_all();
    }
}

fn names_that_move() -> MutexGuard<'static, Vec<OsString>> {
    MOVING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn name_of(path: &Path) -> OsString {
    path.file_name().unwrap_or_default().to_ascii_lowercase()
}

pub(crate) fn moving<T>(target: &Path, exchange: impl FnOnce() -> T) -> T {
    let name = name_of(target);
    names_that_move().push(name.clone());
    let _moving = Moving(name);
    exchange()
}

fn wait_until_it_has_moved(path: &Path) -> bool {
    let name = name_of(path);
    let mut names = names_that_move();
    let is_moving = names.contains(&name);
    while names.contains(&name) {
        names = MOVED.wait(names).unwrap_or_else(PoisonError::into_inner);
    }
    is_moving
}

fn is_denied(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ACCESS_DENIED)
}

pub(crate) fn beside_own_replacements<T>(
    path: &Path,
    mut open: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut was_missing = false;
    for _ in WAITS {
        let ended = ENDED.load(Ordering::SeqCst);
        let opened = open();
        let is_alone = BEGUN.load(Ordering::SeqCst) == ended;
        match &opened {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !wait_until_it_has_moved(path) && (is_alone || was_missing) {
                    return opened;
                }
                was_missing = true;
            }
            Err(error) if is_denied(error) && !is_alone => let_own_replacements_end(),
            _ => return opened,
        }
    }
    open()
}

fn let_own_replacements_end() {
    drop(REPLACING.write().unwrap_or_else(PoisonError::into_inner));
}

#[derive(Debug)]
struct InVain {
    waited: Duration,
    until: Option<Instant>,
    paths: BTreeSet<PathBuf>,
}

#[derive(Debug)]
pub(crate) struct Limit {
    most: Duration,
    rest: Duration,
    in_vain: Mutex<InVain>,
}

impl Limit {
    pub(crate) const fn of_a_run() -> Self {
        Self::new(MOST_IN_VAIN, REST)
    }

    const fn new(most: Duration, rest: Duration) -> Self {
        Self {
            most,
            rest,
            in_vain: Mutex::new(InVain {
                waited: Duration::ZERO,
                until: None,
                paths: BTreeSet::new(),
            }),
        }
    }

    fn in_vain(&self) -> MutexGuard<'_, InVain> {
        self.in_vain.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn allows(&self, path: &Path) -> bool {
        let mut in_vain = self.in_vain();
        if in_vain.until.is_some_and(|end| end.elapsed() >= self.rest) {
            in_vain.waited = Duration::ZERO;
            in_vain.until = None;
            in_vain.paths.clear();
        }
        in_vain.waited < self.most && !in_vain.paths.contains(path)
    }

    fn waited_in_vain(&self, path: &Path, from: Instant, to: Instant) {
        let mut in_vain = self.in_vain();
        let from = in_vain.until.map_or(from, |end| end.max(from));
        in_vain.waited += to.saturating_duration_since(from);
        in_vain.until = in_vain.until.max(Some(to));
        _ = in_vain.paths.insert(path.to_path_buf());
    }

    pub(crate) fn wait<T>(
        &self,
        path: &Path,
        mut open: impl FnMut() -> io::Result<T>,
    ) -> io::Result<T> {
        let mut open = || beside_own_replacements(path, &mut open);
        match open() {
            Err(error) if is_locked(&error) => {}
            done => return done,
        }
        let mut open = || {
            let_own_replacements_end();
            open()
        };
        let mut opened = open();
        let started = Instant::now();
        for wait in WAITS {
            if !opened.as_ref().is_err_and(is_locked) || !self.allows(path) {
                return opened;
            }
            std::thread::sleep(wait);
            opened = open();
        }
        if opened.as_ref().is_err_and(is_locked) {
            self.waited_in_vain(path, started, Instant::now());
        }
        opened
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Barrier, Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    use super::{
        ACCESS_DENIED, BUSY, Limit, MOST_IN_VAIN, REST, WAITS, is_busy, moving, rename_over,
        replacing,
    };

    const FILE_NOT_FOUND: i32 = 2;
    const DELETE_PENDING: i32 = 303;

    static ALONE: Mutex<()> = Mutex::new(());

    fn alone() -> MutexGuard<'static, ()> {
        ALONE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tries(limit: &Limit, path: &str, answers: impl Fn(usize) -> Option<i32>) -> (usize, bool) {
        let mut tries = 0;
        let read = limit.wait(Path::new(path), || {
            tries += 1;
            answers(tries).map_or(Ok("text"), |code| Err(io::Error::from_raw_os_error(code)))
        });
        (tries, read.is_ok())
    }

    #[test]
    fn a_file_that_is_let_go_is_read() {
        let _alone = alone();
        for code in BUSY {
            let let_go_after = |held: usize| {
                tries(&Limit::of_a_run(), "a", move |tries| {
                    (tries <= held).then_some(code)
                })
            };
            assert_eq!(let_go_after(1), (2, true), "{code}");
            assert_eq!(let_go_after(3), (4, true), "{code}");
        }
    }

    #[test]
    fn a_rename_over_a_file_that_another_program_has_open_waits_for_it() {
        let _alone = alone();
        let renamed = |answers: fn(usize) -> Option<i32>| {
            let tries = Cell::new(0);
            let renamed = rename_over(|| {
                tries.set(tries.get() + 1);
                answers(tries.get()).map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(code)))
            });
            (tries.get(), renamed.map_err(|error| error.raw_os_error()))
        };
        assert_eq!(renamed(|_| None), (1, Ok(())));
        assert_eq!(
            renamed(|tries| (tries < 3).then_some(ACCESS_DENIED)),
            (3, Ok(()))
        );
        assert_eq!(renamed(|tries| (tries < 4).then_some(BUSY[0])), (4, Ok(())));
        assert_eq!(
            renamed(|_| Some(FILE_NOT_FOUND)),
            (1, Err(Some(FILE_NOT_FOUND)))
        );
        assert_eq!(
            renamed(|_| Some(ACCESS_DENIED)),
            (WAITS.len() + 1, Err(Some(ACCESS_DENIED)))
        );
    }

    #[test]
    fn a_file_that_nobody_holds_is_opened_once() {
        let _alone = alone();
        assert_eq!(tries(&Limit::of_a_run(), "a", |_| None), (1, true));
    }

    #[test]
    fn a_file_that_may_not_be_read_or_is_missing_is_told_at_once() {
        let _alone = alone();
        for code in [ACCESS_DENIED, FILE_NOT_FOUND, DELETE_PENDING] {
            assert!(!is_busy(code));
            let started = Instant::now();
            let (tries, is_read) = tries(&Limit::of_a_run(), "a", |_| Some(code));
            assert!(!is_read, "{code}");
            assert!(tries == 1 || code == ACCESS_DENIED, "{code}: {tries}");
            assert!(started.elapsed() < Duration::from_secs(1), "{code}");
        }
        let removed = |tries: usize| Some(if tries < 3 { BUSY[0] } else { FILE_NOT_FOUND });
        assert_eq!(tries(&Limit::of_a_run(), "a", removed), (3, false));
        let other = Limit::of_a_run().wait(Path::new("a"), || -> io::Result<()> {
            Err(io::ErrorKind::PermissionDenied.into())
        });
        assert_eq!(
            other.unwrap_err().kind(),
            io::ErrorKind::PermissionDenied,
            "an error without a code"
        );
    }

    #[test]
    fn a_file_that_stays_locked_is_told_with_its_reason_and_waited_for_once() {
        let _alone = alone();
        let limit = Limit::of_a_run();
        let started = Instant::now();
        let read = limit.wait(Path::new("a"), || -> io::Result<()> {
            Err(io::Error::from_raw_os_error(BUSY[0]))
        });
        assert_eq!(read.unwrap_err().raw_os_error(), Some(BUSY[0]));
        assert!(started.elapsed() >= WAITS.iter().sum());
        assert_eq!(tries(&limit, "a", |_| Some(BUSY[0])), (2, false));
        assert_eq!(
            tries(&limit, "b", |tries| (tries < 5).then_some(BUSY[0])),
            (5, true),
            "another file still gets its time"
        );
    }

    #[test]
    fn a_thousand_locked_files_share_one_limit() {
        let _alone = alone();
        let limit = Limit::of_a_run();
        let whole = WAITS.len() + 2;
        let all: usize = (0..1000)
            .map(|file| tries(&limit, &file.to_string(), |_| Some(BUSY[0])).0)
            .sum();
        let full = MOST_IN_VAIN.as_millis() / WAITS.iter().sum::<Duration>().as_millis();
        let full = usize::try_from(full).unwrap();
        assert!(all <= full * whole + (1000 - full) * 2, "{all} tries");
        assert!(all > 2000, "{all} tries");
    }

    #[test]
    fn files_that_threads_wait_for_at_the_same_time_spend_the_limit_once() {
        let _alone = alone();
        let limit = Limit::of_a_run();
        let start = Barrier::new(16);
        std::thread::scope(|scope| {
            for file in 0..16 {
                let (limit, start) = (&limit, &start);
                _ = scope.spawn(move || {
                    _ = start.wait();
                    let found = tries(limit, &file.to_string(), |_| Some(BUSY[0]));
                    assert_eq!(found, (WAITS.len() + 2, false));
                });
            }
        });
        assert!(limit.allows(Path::new("another")));
    }

    #[test]
    fn overlapping_waits_are_counted_once_and_a_rest_gives_the_limit_back() {
        let limit = Limit::new(Duration::from_secs(10), REST);
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        limit.waited_in_vain(Path::new("a"), at(0), at(4));
        limit.waited_in_vain(Path::new("b"), at(1), at(5));
        limit.waited_in_vain(Path::new("c"), at(2), at(3));
        assert_eq!(limit.in_vain().waited, Duration::from_secs(5));
        limit.waited_in_vain(Path::new("d"), at(20), at(25));
        assert!(!limit.allows(Path::new("e")));
        let rested = Limit::new(Duration::from_millis(1), Duration::from_millis(20));
        rested.waited_in_vain(Path::new("a"), start, start + Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(30));
        assert!(rested.allows(Path::new("a")));
    }

    #[test]
    fn a_file_that_rasp_itself_replaces_is_read_without_a_limit() {
        let _alone = alone();
        for code in [BUSY[0], ACCESS_DENIED] {
            read_while_it_is_replaced(code);
        }
    }

    #[test]
    fn a_file_that_is_missing_while_rasp_moves_it_is_read() {
        let _alone = alone();
        for (path, is_found) in [("folder/A.json", true), ("folder/b.json", false)] {
            let is_gone = AtomicBool::new(false);
            let begun = Barrier::new(2);
            std::thread::scope(|scope| {
                _ = scope.spawn(|| {
                    moving(Path::new("folder/a.json"), || {
                        is_gone.store(true, Ordering::SeqCst);
                        _ = begun.wait();
                        std::thread::sleep(Duration::from_millis(500));
                        is_gone.store(false, Ordering::SeqCst);
                    });
                });
                _ = begun.wait();
                let gone = |_| is_gone.load(Ordering::SeqCst).then_some(FILE_NOT_FOUND);
                let found = tries(&Limit::of_a_run(), path, gone);
                assert_eq!(found, (usize::from(is_found) + 1, is_found), "{path}");
            });
        }
    }

    fn read_while_it_is_replaced(code: i32) {
        let limit = Limit::new(Duration::ZERO, REST);
        let is_held = AtomicBool::new(false);
        let begun = Barrier::new(2);
        std::thread::scope(|scope| {
            _ = scope.spawn(|| {
                replacing(|| {
                    is_held.store(true, Ordering::SeqCst);
                    _ = begun.wait();
                    std::thread::sleep(Duration::from_millis(500));
                    is_held.store(false, Ordering::SeqCst);
                });
            });
            _ = begun.wait();
            let held = |_| is_held.load(Ordering::SeqCst).then_some(code);
            assert_eq!(tries(&limit, "a", held), (2, true));
        });
    }
}
