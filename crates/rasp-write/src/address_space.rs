use std::hint::black_box;
use std::io;
use std::path::Path;
use std::sync::OnceLock;

const FOR_EVERYTHING_ELSE: u64 = 32 << 20;
const FOR_EACH_THREAD: u64 = 256 << 10;
const FOR_THE_WORK_OF_A_THREAD: u64 = 12 << 20;
const FOR_EACH_BYTE_OF_A_FILE: u64 = 32;
const LEAST_TO_START: u64 = 8 << 20;
const LEAST_TO_READ: u64 = 16 << 20;
const LEAST_ARENA: u64 = 96 << 20;
const PART: usize = 64 << 10;
const PARTS: usize = 40;
const LIMIT_REACHED: &str = "the limit on the address space";

static ARENA: OnceLock<u64> = OnceLock::new();

#[derive(Debug, Clone, Copy)]
struct Room {
    unmapped: u64,
    idle: u64,
}

impl Room {
    const fn all(self) -> u64 {
        self.unmapped.saturating_add(self.idle)
    }

    fn holds(self, stacks: u64, work: u64) -> bool {
        stacks.saturating_add(LEAST_TO_START) <= self.unmapped
            && stacks.saturating_add(work) <= self.all()
    }
}

pub fn claim_stack() -> io::Result<()> {
    let Some(limit) = limit() else {
        return Ok(());
    };
    let Size { mapped, data, .. } = Size::now();
    _ = ARENA.set(if data < LEAST_ARENA { 0 } else { data });
    let left = limit.saturating_sub(mapped);
    if left < LEAST_TO_START {
        return Err(too_little("rasp", left));
    }
    if stack_may_grow() {
        claim(PARTS);
    }
    Ok(())
}

pub fn has_space_for(threads: usize, stack: usize) -> io::Result<()> {
    let Some(room) = room() else {
        return Ok(());
    };
    if room.holds(stacks(threads, stack), FOR_EVERYTHING_ELSE) {
        return Ok(());
    }
    Err(too_little(&named(threads, stack), room.unmapped))
}

pub(crate) fn has_space_to_work(threads: usize, stack: usize) -> io::Result<()> {
    let Some(room) = room() else {
        return Ok(());
    };
    let work = count(threads).saturating_mul(FOR_THE_WORK_OF_A_THREAD);
    let work = work.saturating_add(FOR_EVERYTHING_ELSE);
    if room.holds(stacks(threads, stack), work) {
        return Ok(());
    }
    let what = format!("the work of {}", named(threads, stack));
    Err(too_little(&what, room.unmapped))
}

pub fn has_space_to_read(path: &Path) -> io::Result<()> {
    if limit().is_none() {
        return Ok(());
    }
    has_space_for_a_file(std::fs::metadata(path)?.len())
}

pub fn has_space_for_a_file(len: u64) -> io::Result<()> {
    let Some(room) = room() else {
        return Ok(());
    };
    let needed = len.saturating_mul(FOR_EACH_BYTE_OF_A_FILE);
    if room.holds(0, needed.saturating_add(LEAST_TO_READ)) {
        return Ok(());
    }
    let what = format!("the work on a file of {} KiB", len.div_ceil(1 << 10));
    Err(too_little(&what, room.all()))
}

pub fn is_too_little_space(reason: &str) -> bool {
    reason.contains(LIMIT_REACHED)
}

fn count(threads: usize) -> u64 {
    u64::try_from(threads).unwrap_or(u64::MAX)
}

fn stacks(threads: usize, stack: usize) -> u64 {
    let each = count(stack).saturating_add(FOR_EACH_THREAD);
    count(threads).saturating_mul(each)
}

fn named(threads: usize, stack: usize) -> String {
    format!("{threads} threads with {} MiB stacks", stack >> 20)
}

fn too_little(what: &str, left: u64) -> io::Error {
    io::Error::other(format!(
        "{LIMIT_REACHED} leaves {} MiB, too little for {what}",
        left >> 20
    ))
}

fn room() -> Option<Room> {
    let limit = limit()?;
    let Size { mapped, used, .. } = Size::now();
    Some(Room {
        unmapped: limit.saturating_sub(mapped),
        idle: ARENA.get().map_or(0, |arena| arena.saturating_sub(used)),
    })
}

fn limit() -> Option<u64> {
    static LIMIT: OnceLock<Option<u64>> = OnceLock::new();
    *LIMIT.get_or_init(find_limit)
}

#[derive(Debug, Default, Clone, Copy)]
struct Size {
    mapped: u64,
    data: u64,
    used: u64,
}

impl Size {
    fn now() -> Self {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        Self::read(&status)
    }

    fn read(status: &str) -> Self {
        let find = |name: &str| {
            let mut lines = status.lines();
            let size = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
            let kibibytes = size.trim().strip_suffix("kB")?.trim_end();
            Some(kibibytes.parse::<u64>().ok()? << 10)
        };
        Self {
            mapped: find("VmSize").unwrap_or_default(),
            data: find("VmData").unwrap_or_default(),
            used: find("RssAnon").unwrap_or(u64::MAX),
        }
    }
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
fn stack_may_grow() -> bool {
    use nix::sys::resource::{Resource, getrlimit};
    getrlimit(Resource::RLIMIT_STACK).is_ok_and(|(limit, _)| limit >= LEAST_TO_START)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn find_limit() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn stack_may_grow() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{FOR_EVERYTHING_ELSE, Room, Size, claim, stacks};

    const fn mebibytes(count: u64) -> u64 {
        count << 20
    }

    fn fits(unmapped: u64, idle: u64, threads: usize, stack: usize) -> bool {
        Room { unmapped, idle }.holds(stacks(threads, stack), FOR_EVERYTHING_ELSE)
    }

    #[test]
    fn threads_fit_only_with_room_for_everything_else() {
        assert!(fits(mebibytes(97), 0, 1, 64 << 20));
        assert!(!fits(mebibytes(96), 0, 1, 64 << 20));
        assert!(!fits(mebibytes(1367), 0, 64, 64 << 20));
        assert!(fits(mebibytes(5000), 0, 64, 64 << 20));
        assert!(!fits(u64::MAX - 1, 0, usize::MAX, usize::MAX));
    }

    #[test]
    fn stacks_never_go_into_memory_that_the_allocator_holds() {
        assert!(fits(mebibytes(73), mebibytes(100), 1, 64 << 20));
        assert!(!fits(mebibytes(72), mebibytes(100), 1, 64 << 20));
    }

    #[test]
    fn the_size_of_the_process_is_read() {
        let size = Size::read("Name:\ta\nVmSize:\t  2048 kB\nVmData:\t 1024 kB\nRssAnon:\t 4 kB\n");
        assert_eq!(
            (size.mapped, size.data, size.used),
            (mebibytes(2), mebibytes(1), 4096)
        );
        assert_eq!(Size::read("").used, u64::MAX);
    }

    #[test]
    fn a_part_of_the_stack_can_be_claimed() {
        claim(8);
    }
}
