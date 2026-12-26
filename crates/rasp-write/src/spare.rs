use std::hint::black_box;
use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread::{Builder, scope};

const SPARE: usize = 2;
const BLOCK: usize = 64;
pub(crate) const USUAL_STACK: usize = 2 << 20;

pub fn can_start(threads: usize) -> io::Result<()> {
    crate::has_space_for(threads + SPARE, USUAL_STACK)?;
    let gate = Mutex::new(());
    scope(|scope| {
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
    })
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
