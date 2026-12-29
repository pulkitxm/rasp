use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{LazyLock, RwLock};
use std::thread::{Builder, available_parallelism, scope};

pub const SMALLEST: usize = 64 << 20;
pub const TIGHT: usize = 16 << 20;
const HEAP_OF_A_THREAD: usize = 64 << 20;
const LEFT_FOR_THE_WORK: usize = 128 << 20;
#[cfg(target_pointer_width = "64")]
const LARGE: [usize; 2] = [4 << 30, 1 << 30];
#[cfg(not(target_pointer_width = "64"))]
const LARGE: [usize; 0] = [];
#[cfg(target_pointer_width = "64")]
const RESERVED_AT_MOST: usize = 256 << 30;
#[cfg(not(target_pointer_width = "64"))]
const RESERVED_AT_MOST: usize = 0;

static LARGEST: LazyLock<usize> = LazyLock::new(|| {
    let starts = |size: &usize| {
        let thread = Builder::new().stack_size(*size).spawn(|| {});
        thread.is_ok_and(|thread| thread.join().is_ok())
    };
    if *IS_LIMITED {
        SMALLEST
    } else {
        LARGE.into_iter().find(starts).unwrap_or(SMALLEST)
    }
});

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn prepare_for_a_memory_limit() {
    use std::os::unix::process::CommandExt;

    const FEW_HEAPS: [(&str, &str); 2] =
        [("MALLOC_ARENA_MAX", "1"), ("MIMALLOC_ARENA_RESERVE", "0")];
    let unset: Vec<_> = FEW_HEAPS
        .into_iter()
        .filter(|(name, _)| std::env::var_os(name).is_none())
        .collect();
    if !*IS_LIMITED {
        return;
    }
    stop_at_the_first_panic();
    if unset.is_empty() {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut args = std::env::args_os();
    let mut command = std::process::Command::new(program);
    if let Some(name) = args.next() {
        _ = command.arg0(name);
    }
    drop(command.args(args).envs(unset).exec());
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn stop_at_the_first_panic() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::abort();
    }));
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub const fn prepare_for_a_memory_limit() {}

#[cfg(target_os = "linux")]
static IS_LIMITED: LazyLock<bool> = LazyLock::new(|| {
    use nix::sys::resource::{RLIM_INFINITY, Resource, getrlimit};
    let limits = [Resource::RLIMIT_AS, Resource::RLIMIT_DATA].map(|resource| {
        let (limit, _) = getrlimit(resource).ok()?;
        Some((limit != RLIM_INFINITY).then_some(limit))
    });
    has_limit(&limits, &read("/proc/sys/vm/overcommit_memory"))
});

#[cfg(not(target_os = "linux"))]
static IS_LIMITED: LazyLock<bool> = LazyLock::new(|| false);

#[must_use]
pub fn is_limited() -> bool {
    *IS_LIMITED
}

fn read(file: &str) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

fn room() -> Option<usize> {
    let meminfo = read("/proc/meminfo");
    let overcommit = read("/proc/sys/vm/overcommit_memory");
    room_in(
        &read("/proc/self/limits"),
        &read("/proc/self/status"),
        (overcommit.trim() == "2").then_some(meminfo.as_str()),
    )
}

fn room_in(limits: &str, status: &str, strict: Option<&str>) -> Option<usize> {
    let number = |text: &str, name: &str| {
        let value = text.lines().find_map(|line| line.strip_prefix(name))?;
        value.split_whitespace().next()?.parse::<usize>().ok()
    };
    let used = |name| number(status, name).map(|kibibytes| kibibytes.saturating_mul(1024));
    let under = |limit, in_use| Some(number(limits, limit)?.saturating_sub(used(in_use)?));
    let committed = strict.and_then(|meminfo| {
        let limit = number(meminfo, "CommitLimit:")?;
        let left = limit.saturating_sub(number(meminfo, "Committed_AS:")?);
        Some(left.saturating_mul(1024))
    });
    [
        under("Max address space", "VmSize:"),
        under("Max data size", "VmData:"),
        committed,
    ]
    .into_iter()
    .flatten()
    .min()
}

fn fit(threads: usize, room: usize) -> usize {
    threads.min(room / 2 / (SMALLEST + HEAP_OF_A_THREAD)).max(1)
}

#[must_use]
pub fn threads_with_room(threads: usize) -> usize {
    let room = if *IS_LIMITED { room() } else { None };
    room.map_or(threads, |room| {
        threads.min(room / (SMALLEST + HEAP_OF_A_THREAD)).max(1)
    })
}

#[cfg(any(test, target_os = "linux"))]
fn has_limit<T>(limits: &[Option<Option<T>>], overcommit: &str) -> bool {
    limits.iter().any(|limit| !matches!(limit, Some(None))) || overcommit.trim() == "2"
}

static SMALLEST_IN_USE: AtomicUsize = AtomicUsize::new(usize::MAX);

#[must_use]
pub fn smallest_in_use() -> usize {
    size(0).min(SMALLEST_IN_USE.load(Ordering::Relaxed))
}

pub(crate) fn threads_or_cores(threads: usize) -> usize {
    if threads == 0 { *CORES } else { threads }
}

static CORES: LazyLock<usize> = LazyLock::new(|| available_parallelism().map_or(1, usize::from));

#[must_use]
pub fn size(threads: usize) -> usize {
    let threads = threads_or_cores(threads);
    let size = LARGE
        .into_iter()
        .filter(|size| *size <= *LARGEST)
        .find(|size| threads.saturating_mul(*size) <= RESERVED_AT_MOST)
        .unwrap_or(SMALLEST);
    _ = SMALLEST_IN_USE.fetch_min(size, Ordering::Relaxed);
    size
}

fn note(stack: usize) {
    _ = SMALLEST_IN_USE.fetch_min(stack, Ordering::Relaxed);
}

pub fn start<T, E>(
    threads: usize,
    start: impl FnMut(usize, usize) -> Result<T, E>,
) -> Result<T, E> {
    start_with(threads, note, start)
}

fn start_with<T, E>(
    threads: usize,
    mut note: impl FnMut(usize),
    mut start: impl FnMut(usize, usize) -> Result<T, E>,
) -> Result<T, E> {
    let threads = threads_or_cores(threads);
    let room = if *IS_LIMITED { room() } else { None };
    let (mut threads, mut stack) = match room {
        Some(room) => (fit(threads, room), SMALLEST),
        None => (threads, size(threads)),
    };
    loop {
        note(stack);
        match start(threads, stack) {
            Ok(started) => return Ok(started),
            Err(_) if threads > 1 => threads /= 2,
            Err(_) if stack > SMALLEST => stack = SMALLEST,
            Err(_) if stack > TIGHT => stack = (stack / 2).max(TIGHT),
            Err(error) => return Err(error),
        }
    }
}

pub fn start_that_fit<T>(
    threads: usize,
    beside: usize,
    start: impl FnMut(usize, usize) -> io::Result<T>,
) -> io::Result<T> {
    start_that_fit_with(threads, beside, note, start)
}

fn start_that_fit_with<T>(
    threads: usize,
    beside: usize,
    note: impl FnMut(usize),
    start: impl FnMut(usize, usize) -> io::Result<T>,
) -> io::Result<T> {
    let own = SMALLEST;
    let fit = crate::threads_that_fit(threads_or_cores(threads), crate::Stacks { own, beside });
    let threads = *fit.as_ref().unwrap_or(&1);
    start_with(threads, note, start).map_err(|error| fit.err().unwrap_or(error))
}

fn has_room(sizes: &[usize]) -> io::Result<()> {
    let mut held = Vec::with_capacity(sizes.len());
    for size in sizes {
        let mut room = Vec::<u8>::new();
        room.try_reserve_exact(*size).map_err(io::Error::other)?;
        held.push(room);
    }
    drop(std::hint::black_box(held));
    Ok(())
}

const fn left_beside(stack: usize) -> usize {
    if stack > TIGHT {
        LEFT_FOR_THE_WORK
    } else {
        stack
    }
}

pub fn probe(threads: usize, stack: usize) -> io::Result<()> {
    if !*IS_LIMITED {
        return Ok(());
    }
    let gate = RwLock::new(());
    let (allocated, running) = channel();
    let closed = gate.write();
    scope(|scope| {
        let mut threads_to_join = Vec::with_capacity(threads);
        let started = (0..threads).try_for_each(|_| {
            has_room(&[stack, left_beside(stack)])?;
            let (gate, allocated) = (&gate, allocated.clone());
            Builder::new()
                .stack_size(stack)
                .spawn_scoped(scope, move || {
                    drop(std::hint::black_box(Vec::<u8>::with_capacity(1)));
                    _ = allocated.send(());
                    drop(gate.read());
                })
                .map(|thread| threads_to_join.push(thread))
        });
        drop(allocated);
        let started = started.and_then(|()| {
            running.iter().take(threads).for_each(drop);
            has_room(&[left_beside(stack)])
        });
        drop(closed);
        for thread in threads_to_join {
            _ = thread.join();
        }
        started
    })
}

pub fn run<T: Send>(run: impl FnOnce() -> T + Send) -> io::Result<T> {
    run_on_at_most(usize::MAX, |_| run())
}

pub fn run_on_at_most<T: Send>(most: usize, run: impl FnOnce(usize) -> T + Send) -> io::Result<T> {
    run_with(most, note, run)
}

pub fn run_aside<T: Send>(most: usize, run: impl FnOnce(usize) -> T + Send) -> io::Result<T> {
    run_with(most, |_| {}, run)
}

fn run_with<T: Send>(
    most: usize,
    note: fn(usize),
    run: impl FnOnce(usize) -> T + Send,
) -> io::Result<T> {
    let mut run = Some(run);
    let mut result = None;
    run_once(most, note, &mut |stack| {
        result = run.take().map(|run| run(stack));
    })?;
    result.ok_or_else(|| io::Error::other("the thread gave no result"))
}

fn run_once(most: usize, note: fn(usize), run: &mut (dyn FnMut(usize) + Send)) -> io::Result<()> {
    let stack = if most <= SMALLEST && !*IS_LIMITED {
        most
    } else {
        start_that_fit_with(1, 0, note, |_, stack| {
            let stack = stack.min(most);
            probe(1, stack).map(|()| stack)
        })?
    };
    scope(|scope| {
        Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, || run(stack))?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::{SMALLEST, TIGHT, fit, has_limit, room_in, size};

    #[test]
    fn a_tight_limit_gives_fewer_threads() {
        assert_eq!(fit(64, 1 << 40), 64);
        assert_eq!(fit(64, 20 * SMALLEST), 5);
        assert_eq!(fit(4, 4 * SMALLEST), 1);
        assert_eq!(fit(4, SMALLEST), 1);
        assert_eq!(fit(4, 0), 1);
    }

    #[test]
    fn a_start_that_fails_is_tried_with_less() {
        let mut tried = Vec::new();
        let started = super::start(4, |threads, stack| {
            tried.push((threads, stack));
            if stack > TIGHT { Err("no") } else { Ok(stack) }
        });
        assert_eq!(started, Ok(TIGHT));
        assert_eq!(tried.first().map(|(threads, _)| *threads), Some(4));
        assert_eq!(tried.last(), Some(&(1, TIGHT)));
        let smallest = tried.iter().position(|tried| *tried == (1, SMALLEST));
        let smaller = tried.iter().position(|(_, stack)| *stack < SMALLEST);
        assert!(smallest < smaller, "{tried:?}");
        assert_eq!(super::start(2, |_, _| Err::<(), _>("never")), Err("never"));
    }

    #[test]
    fn a_larger_stack_leaves_the_work_as_much_as_a_smaller_one() {
        assert_eq!(super::left_beside(TIGHT), TIGHT);
        assert_eq!(super::left_beside(2 * TIGHT), super::LEFT_FOR_THE_WORK);
        assert_eq!(super::left_beside(SMALLEST), super::LEFT_FOR_THE_WORK);
    }

    #[test]
    fn room_is_what_the_tightest_limit_leaves() {
        let limits = "Max data size             unlimited            unlimited            bytes\n\
                      Max address space         2097152000           unlimited            bytes\n";
        let status = "VmSize:\t  102400 kB\nVmData:\t    1024 kB\n";
        let meminfo = "CommitLimit:    1048576 kB\nCommitted_AS:    524288 kB\n";
        assert_eq!(
            room_in(limits, status, None),
            Some(2_097_152_000 - (100 << 20))
        );
        assert_eq!(room_in(limits, status, Some(meminfo)), Some(512 << 20));
        assert_eq!(room_in("", status, None), None);
    }

    #[test]
    fn code_that_needs_more_than_the_smallest_stack_runs() {
        fn deep(levels: usize) -> usize {
            let used = std::hint::black_box([levels; 64]);
            if levels == 0 {
                0
            } else {
                1 + deep(levels - 1) + used.len() - 64
            }
        }
        let levels = if size(1) > SMALLEST {
            SMALLEST / 256
        } else {
            SMALLEST / 8192
        };
        assert_eq!(super::run(move || deep(levels)).unwrap(), levels);
    }

    #[test]
    fn room_that_cannot_be_reserved_is_an_error() {
        assert!(super::has_room(&[1 << 20, 1 << 20]).is_ok());
        assert!(super::has_room(&[1 << 20, usize::MAX >> 1]).is_err());
    }

    #[test]
    fn many_threads_get_small_stacks() {
        assert_eq!(size(100_000), SMALLEST);
        assert!(size(1) >= SMALLEST);
        assert_eq!(super::run(|| 1).unwrap(), 1);
        assert_eq!(super::run_on_at_most(TIGHT, |stack| stack).unwrap(), TIGHT);
    }

    #[test]
    fn a_limit_of_the_address_space_is_seen() {
        let unlimited: [Option<Option<u64>>; 2] = [Some(None), Some(None)];
        assert!(!has_limit(&unlimited, "0\n"));
        assert!(!has_limit(&unlimited, "1\n"));
        assert!(!has_limit(&unlimited, ""));
        assert!(has_limit(&unlimited, "2\n"));
        assert!(has_limit(
            &[Some(Some(16_384_000_000_u64)), Some(None)],
            "0\n"
        ));
        assert!(has_limit(
            &[Some(None), Some(Some(3_072_000_000_u64))],
            "0\n"
        ));
        assert!(has_limit::<u64>(&[None, Some(None)], "0\n"));
        assert!(has_limit::<u64>(&[Some(None), None], ""));
    }
}
