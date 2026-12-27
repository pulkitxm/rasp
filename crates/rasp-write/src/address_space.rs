use std::cell::Cell;
use std::hint::black_box;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

const FOR_EVERYTHING_ELSE: u64 = 32 << 20;
const FOR_EACH_THREAD: u64 = 256 << 10;
const FOR_THE_WORK_OF_A_THREAD: u64 = 8 << 20;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LEAST_STACK: u64 = 12 << 20;
const LEAST_TO_START: u64 = if cfg!(debug_assertions) { 24 } else { 12 } << 20;
const LEFT_FOR_EACH_BYTE_OF_A_FILE: u64 = 256 << 10;
const SMALL_FILE: u64 = 128 << 10;
const MORE_THAN_RESERVED: u64 = 16 << 30;
const BESIDE_THE_POOL: usize = 2;
const PART: usize = 64 << 10;
const PARTS: usize = 40;
const REASON: &str = "the limit on the address space leaves";

static LACK: Mutex<Option<String>> = Mutex::new(None);
static FOR_EACH_BYTE: AtomicU64 = AtomicU64::new(Work::Read as u64);
static CLAIMED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static OWN_CLAIM: Cell<u64> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy)]
pub enum Work {
    Read = 16,
    Lint = 64,
    Score = 96,
    Format = 128,
}

pub fn expect(work: Work) {
    _ = FOR_EACH_BYTE.fetch_max(work as u64, Ordering::Relaxed);
}

pub fn is_short_of_space() -> bool {
    limit().is_some_and(|limit| limit < MORE_THAN_RESERVED)
}

pub fn claim_stack() -> io::Result<()> {
    let Some(left) = left() else {
        return Ok(());
    };
    if left < LEAST_TO_START {
        return Err(too_little("rasp", left));
    }
    if stack_may_grow() {
        claim(PARTS);
    }
    Ok(())
}

pub fn has_space_for(threads: usize, stack: usize) -> io::Result<()> {
    let Some(left) = left() else {
        return Ok(());
    };
    if fits(left, threads, stack, FOR_EVERYTHING_ELSE) {
        return Ok(());
    }
    let stack = stack >> 20;
    let threads = match threads {
        1 => format!("a thread with a {stack} MiB stack"),
        _ => format!("{threads} threads with {stack} MiB stacks"),
    };
    Err(too_little(&threads, left))
}

pub fn has_space_to_work(command: &str, mebibytes: u64) -> io::Result<()> {
    match left() {
        Some(left) if left >> 20 < mebibytes => Err(too_little(command, left)),
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Stacks {
    pub own: usize,
    pub beside: usize,
}

pub fn threads_that_fit(most: usize, stacks: Stacks) -> io::Result<usize> {
    let Some(left) = left() else {
        return Ok(most);
    };
    fitting(left, most, stacks).ok_or_else(|| {
        let stack = (stacks.own + stacks.beside) >> 20;
        too_little(&format!("a thread with {stack} MiB of stack"), left)
    })
}

pub fn all_threads_fit(threads: usize, stacks: Stacks) -> io::Result<usize> {
    let Some(left) = left() else {
        return Ok(threads);
    };
    let fit = fitting(left, threads, stacks).filter(|fit| *fit == threads);
    fit.ok_or_else(|| {
        let stack = (stacks.own + stacks.beside) >> 20;
        too_little(
            &format!("{threads} threads with {stack} MiB of stack"),
            left,
        )
    })
}

fn fitting(left: u64, most: usize, stacks: Stacks) -> Option<usize> {
    let beside = if stacks.beside == 0 {
        0
    } else {
        BESIDE_THE_POOL
    };
    let fit = |threads: usize| {
        let of_others = stacks.beside.saturating_mul(threads.saturating_add(beside));
        let work = count(threads).saturating_mul(FOR_THE_WORK_OF_A_THREAD);
        let work = work.saturating_add(count(of_others));
        let work = work.saturating_add(FOR_EVERYTHING_ELSE);
        fits(left, threads, stacks.own, work)
    };
    let mut most_that_fit = None;
    let mut threads = 1..=most.max(1);
    while !threads.is_empty() {
        let (least, most) = (*threads.start(), *threads.end());
        let middle = least.midpoint(most);
        if fit(middle) {
            most_that_fit = Some(middle);
            threads = middle.saturating_add(1)..=most;
        } else {
            threads = least..=middle - 1;
        }
    }
    most_that_fit
}

pub fn has_space_to_read(path: &Path) -> io::Result<()> {
    if limit().is_none() {
        return Ok(());
    }
    has_space_for_a_file(std::fs::metadata(path)?.len())
}

pub fn has_space_for_a_file(len: u64) -> io::Result<()> {
    let Some(left) = left() else {
        return Ok(());
    };
    let for_each_byte = FOR_EACH_BYTE.load(Ordering::Relaxed);
    let needed = len.saturating_mul(for_each_byte);
    let is_small = len < SMALL_FILE;
    let others = claim_memory(if is_small { 0 } else { needed });
    let needed = if is_small { needed } else { needed + others };
    if needed.saturating_add(for_each_byte * LEFT_FOR_EACH_BYTE_OF_A_FILE) <= left {
        return Ok(());
    }
    _ = claim_memory(0);
    let error = too_little(&format!("a file of {} KiB", len.div_ceil(1 << 10)), left);
    *LACK.lock().unwrap_or_else(PoisonError::into_inner) = Some(error.to_string());
    Err(error)
}

fn claim_memory(needed: u64) -> u64 {
    let before = OWN_CLAIM.replace(needed);
    _ = CLAIMED.fetch_sub(before, Ordering::AcqRel);
    CLAIMED.fetch_add(needed, Ordering::AcqRel)
}

pub fn take_lack_of_space() -> Option<String> {
    LACK.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub fn is_lack_of_space(reason: &str) -> bool {
    reason.contains(REASON)
}

fn fits(left: u64, threads: usize, stack: usize, work: u64) -> bool {
    let each = count(stack).saturating_add(FOR_EACH_THREAD);
    let stacks = count(threads).saturating_mul(each);
    stacks.saturating_add(work) <= left
}

fn count(threads: usize) -> u64 {
    u64::try_from(threads).unwrap_or(u64::MAX)
}

fn too_little(what: &str, left: u64) -> io::Error {
    io::Error::other(format!(
        "{REASON} {} MiB, too little for {what}",
        left >> 20
    ))
}

fn left() -> Option<u64> {
    limit().map(|limit| limit.saturating_sub(used().unwrap_or_default()))
}

fn limit() -> Option<u64> {
    static LIMIT: OnceLock<Option<u64>> = OnceLock::new();
    *LIMIT.get_or_init(find_limit)
}

#[inline(never)]
fn claim(parts: usize) {
    let mut part = [0_u8; PART];
    _ = black_box(&mut part);
    if parts > 0 {
        claim(parts - 1);
    }
    _ = black_box(&part);
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn find_limit() -> Option<u64> {
    use nix::sys::resource::{RLIM_INFINITY, Resource, getrlimit};
    let (limit, _) = getrlimit(Resource::RLIMIT_AS).ok()?;
    (limit != RLIM_INFINITY).then_some(limit)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn used() -> Option<u64> {
    let status =
        crate::once_a_file_is_free(|| std::fs::read_to_string("/proc/self/status")).ok()?;
    let size = status
        .lines()
        .find_map(|line| line.strip_prefix("VmSize:"))?;
    let kibibytes: u64 = size.trim().strip_suffix("kB")?.trim_end().parse().ok()?;
    Some(kibibytes << 10)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn stack_may_grow() -> bool {
    use nix::sys::resource::{Resource, getrlimit};
    getrlimit(Resource::RLIMIT_STACK).is_ok_and(|(limit, _)| limit >= LEAST_STACK)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn find_limit() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn used() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn stack_may_grow() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{FOR_EVERYTHING_ELSE, Stacks, claim, fitting, is_lack_of_space, too_little};

    fn fits(left: u64, threads: usize, stack: usize) -> bool {
        super::fits(left, threads, stack, FOR_EVERYTHING_ELSE)
    }

    #[test]
    fn threads_fit_only_with_room_for_everything_else() {
        let mebibytes = |count: u64| count << 20;
        assert!(fits(mebibytes(97), 1, 64 << 20));
        assert!(!fits(mebibytes(96), 1, 64 << 20));
        assert!(!fits(mebibytes(1367), 64, 64 << 20));
        assert!(fits(mebibytes(5000), 64, 64 << 20));
        assert!(!fits(u64::MAX - 1, usize::MAX, usize::MAX));
    }

    #[test]
    fn fewer_threads_start_where_not_all_of_them_fit() {
        let small = Stacks {
            own: 2 << 20,
            beside: 0,
        };
        let fit = |mebibytes: u64, stacks| fitting(mebibytes << 20, 4, stacks);
        assert_eq!(fit(42, small), None);
        assert_eq!(fit(43, small), Some(1));
        assert_eq!(fit(72, small), Some(3));
        assert_eq!(fit(4096, small), Some(4));
        let large = Stacks {
            own: 64 << 20,
            beside: 64 << 20,
        };
        assert_eq!(fit(296, large), None);
        assert_eq!(fit(297, large), Some(1));
        assert_eq!(fit(4096, large), Some(4));
        assert_eq!(fitting(u64::MAX - 1, 0, small), Some(1));
        assert_eq!(fitting(4096 << 20, usize::MAX, small), Some(396));
        for most in 1..9 {
            assert_eq!(fitting(72 << 20, most, small), Some(most.min(3)));
        }
    }

    #[test]
    fn a_lack_of_space_is_known_by_its_words() {
        let error = too_little("rasp", 3 << 20).to_string();
        assert!(
            error.contains("leaves 3 MiB, too little for rasp"),
            "{error}"
        );
        assert!(is_lack_of_space(&format!("cannot read a.css: {error}")));
        assert!(!is_lack_of_space("permission denied"));
    }

    #[test]
    fn a_thread_claims_memory_for_one_file_at_a_time() {
        let claims = std::thread::spawn(|| [super::claim_memory(5), super::claim_memory(3)]);
        assert_eq!(claims.join().unwrap(), [0, 0]);
        assert_eq!(super::claim_memory(4), 3);
        assert_eq!(super::claim_memory(0), 3);
    }

    #[test]
    fn a_part_of_the_stack_can_be_claimed() {
        claim(8);
    }
}
