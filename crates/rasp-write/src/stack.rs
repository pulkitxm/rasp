use std::io;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{Builder, available_parallelism, scope};

pub const SMALLEST: usize = 64 << 20;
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
    if is_limited() {
        SMALLEST
    } else {
        LARGE.into_iter().find(starts).unwrap_or(SMALLEST)
    }
});

#[cfg(target_os = "linux")]
fn is_limited() -> bool {
    let read = |file| std::fs::read_to_string(file).unwrap_or_default();
    has_limit(
        &read("/proc/self/limits"),
        &read("/proc/sys/vm/overcommit_memory"),
    )
}

#[cfg(not(target_os = "linux"))]
const fn is_limited() -> bool {
    false
}

#[cfg(any(target_os = "linux", test))]
fn has_limit(limits: &str, overcommit: &str) -> bool {
    let is_unlimited = |name| {
        let limit = limits.lines().find_map(|line| line.strip_prefix(name));
        limit.is_some_and(|limit| limit.trim_start().starts_with("unlimited"))
    };
    !["Max address space", "Max data size"]
        .into_iter()
        .all(is_unlimited)
        || overcommit.trim() == "2"
}

static SMALLEST_IN_USE: AtomicUsize = AtomicUsize::new(usize::MAX);

#[must_use]
pub fn smallest_in_use() -> usize {
    size(0).min(SMALLEST_IN_USE.load(Ordering::Relaxed))
}

static CORES: LazyLock<usize> = LazyLock::new(|| available_parallelism().map_or(1, usize::from));

#[must_use]
pub fn size(threads: usize) -> usize {
    let threads = if threads == 0 { *CORES } else { threads };
    let size = LARGE
        .into_iter()
        .filter(|size| *size <= *LARGEST)
        .find(|size| threads.saturating_mul(*size) <= RESERVED_AT_MOST)
        .unwrap_or(SMALLEST);
    _ = SMALLEST_IN_USE.fetch_min(size, Ordering::Relaxed);
    size
}

pub fn run<T: Send>(run: impl FnOnce() -> T + Send) -> io::Result<T> {
    let mut run = Some(run);
    let mut result = None;
    run_once(&mut || result = run.take().map(|run| run()))?;
    result.ok_or_else(|| io::Error::other("the thread gave no result"))
}

fn run_once(run: &mut (dyn FnMut() + Send)) -> io::Result<()> {
    scope(|scope| {
        Builder::new()
            .stack_size(size(1))
            .spawn_scoped(scope, run)?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::{SMALLEST, has_limit, size};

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
    fn many_threads_get_small_stacks() {
        assert_eq!(size(100_000), SMALLEST);
        assert!(size(1) >= SMALLEST);
        assert_eq!(super::run(|| 1).unwrap(), 1);
    }

    #[test]
    fn a_limit_of_the_address_space_is_seen() {
        let limits = |soft: &str, data: &str| {
            format!(
                "Limit                     Soft Limit           Hard Limit           Units     \n\
                 Max cpu time              unlimited            unlimited            seconds   \n\
                 Max data size             {data:<20} unlimited            bytes     \n\
                 Max address space         {soft:<20} unlimited            bytes     \n"
            )
        };
        assert!(!has_limit(&limits("unlimited", "unlimited"), "0\n"));
        assert!(!has_limit(&limits("unlimited", "unlimited"), "1\n"));
        assert!(has_limit(&limits("unlimited", "unlimited"), "2\n"));
        assert!(has_limit(&limits("16384000000", "unlimited"), "0\n"));
        assert!(has_limit(&limits("unlimited", "3072000000"), "0\n"));
        assert!(has_limit("", ""));
    }
}
