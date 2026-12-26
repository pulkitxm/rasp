use std::hint::black_box;
use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread::{Builder, scope};
use std::time::Duration;

const SPARE: usize = 2;
const BLOCK: usize = 64;
const LOOKS: usize = 200;
const BETWEEN_LOOKS: Duration = Duration::from_micros(50);
pub(crate) const USUAL_STACK: usize = 2 << 20;

pub fn can_start(threads: usize) -> io::Result<()> {
    crate::has_space_for(threads + SPARE, USUAL_STACK)?;
    let gate = Mutex::new(());
    let before = running();
    let started = scope(|scope| {
        let shut = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let wait = || {
            let block = black_box(vec![0_u8; BLOCK]);
            drop(gate.lock().unwrap_or_else(PoisonError::into_inner));
            drop(block);
        };
        let start = |_| Builder::new().spawn_scoped(scope, wait);
        let started = (0..threads + SPARE).try_for_each(|at| start(at).map(drop));
        drop(shut);
        started
    });
    for _ in 0..LOOKS {
        if running() <= before {
            break;
        }
        std::thread::sleep(BETWEEN_LOOKS);
    }
    started
}

#[cfg(target_os = "linux")]
fn running() -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::metadata("/proc/self/task").map_or(0, |tasks| tasks.nlink())
}

#[cfg(not(target_os = "linux"))]
const fn running() -> u64 {
    0
}

pub fn is_refused(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::OutOfMemory
    )
}

pub fn both<A: Send, B>(other: impl Fn() -> A + Sync, own: impl FnOnce() -> B) -> (Option<A>, B) {
    scope(|scope| {
        let Ok(started) = Builder::new().spawn_scoped(scope, &other) else {
            let own = own();
            return (Some(other()), own);
        };
        let own = own();
        (started.join().ok(), own)
    })
}
