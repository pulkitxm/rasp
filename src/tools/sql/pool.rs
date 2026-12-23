use std::process::ExitStatus;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::apart::start;
use crate::child::Served;

pub(super) struct Helper {
    pub(super) served: Served,
    pub(super) warm: bool,
    pub(super) used: bool,
}

struct Pool {
    idle: Vec<Helper>,
    alive: usize,
}

static POOL: Mutex<Pool> = Mutex::new(Pool {
    idle: Vec::new(),
    alive: 0,
});
static CHANGED: Condvar = Condvar::new();

fn pool() -> MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(PoisonError::into_inner)
}

const FILES_FOR_EACH: u64 = 8;

fn most() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    #[cfg(unix)]
    if let Ok((files, _)) =
        nix::sys::resource::getrlimit(nix::sys::resource::Resource::RLIMIT_NOFILE)
    {
        let fitting = usize::try_from(files.div_euclid(FILES_FOR_EACH)).unwrap_or(usize::MAX);
        return cores.min(fitting).max(1);
    }
    cores
}

pub(super) fn take(fresh: bool) -> Result<Helper, String> {
    let most = most();
    let mut fresh = fresh;
    let mut all = pool();
    loop {
        if !fresh && let Some(helper) = all.idle.pop() {
            return Ok(helper);
        }
        if fresh
            && all.alive >= most
            && let Some(worn) = all.idle.pop()
        {
            drop(all);
            drop(worn.end());
            all = pool();
            continue;
        }
        if all.alive < most {
            all.alive += 1;
            drop(all);
            match start() {
                Ok(served) => {
                    return Ok(Helper {
                        served,
                        warm: false,
                        used: false,
                    });
                }
                Err(reason) => {
                    all = pool();
                    all.alive -= 1;
                    if all.alive == 0 {
                        CHANGED.notify_all();
                        return Err(reason);
                    }
                    fresh = false;
                }
            }
        }
        if all.idle.is_empty() {
            all = CHANGED.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Helper {
    pub(super) fn give_back(self) {
        pool().idle.push(self);
        CHANGED.notify_one();
    }

    pub(super) fn end(self) -> std::io::Result<ExitStatus> {
        self.end_by(Served::deadline())
    }

    fn end_by(self, deadline: Instant) -> std::io::Result<ExitStatus> {
        let ended = self.served.end_by(deadline);
        pool().alive -= 1;
        CHANGED.notify_one();
        ended
    }
}

pub(crate) fn end_helpers() {
    let mut helpers = std::mem::take(&mut pool().idle);
    for helper in &mut helpers {
        helper.served.dismiss();
    }
    let deadline = Served::deadline();
    for helper in helpers {
        drop(helper.end_by(deadline));
    }
}
