use std::hint::black_box;
use std::io;

const FOR_EVERYTHING_ELSE: u64 = 32 << 20;
const FOR_EACH_THREAD: u64 = 256 << 10;
const LEAST_TO_START: u64 = 8 << 20;
const PART: usize = 64 << 10;
const PARTS: usize = 40;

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
    if fits(left, threads, stack) {
        return Ok(());
    }
    let threads = format!("{threads} threads with {} MiB stacks", stack >> 20);
    Err(too_little(&threads, left))
}

fn fits(left: u64, threads: usize, stack: usize) -> bool {
    let [threads, stack] = [threads, stack].map(|count| u64::try_from(count).unwrap_or(u64::MAX));
    let each = stack.saturating_add(FOR_EACH_THREAD);
    let needed = threads.saturating_mul(each);
    needed.saturating_add(FOR_EVERYTHING_ELSE) <= left
}

fn too_little(what: &str, left: u64) -> io::Error {
    io::Error::other(format!(
        "the limit on the address space leaves {} MiB, too little for {what}",
        left >> 20
    ))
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
fn left() -> Option<u64> {
    use nix::sys::resource::{RLIM_INFINITY, Resource, getrlimit};
    let (limit, _) = getrlimit(Resource::RLIMIT_AS).ok()?;
    (limit != RLIM_INFINITY).then(|| limit.saturating_sub(used().unwrap_or_default()))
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
    getrlimit(Resource::RLIMIT_STACK).is_ok_and(|(limit, _)| limit >= LEAST_TO_START)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn left() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const fn stack_may_grow() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{claim, fits};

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
    fn a_part_of_the_stack_can_be_claimed() {
        claim(8);
    }
}
