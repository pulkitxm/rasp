use std::collections::HashMap;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const LOOK: Duration = Duration::from_millis(500);
const IDLE_PART: u32 = 50;

pub(crate) fn of<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let (done, is_done) = channel::<()>();
    std::thread::scope(|scope| {
        let watch = scope.spawn(move || {
            let mut children = Children::default();
            let mut total = Duration::ZERO;
            let mut looked = Instant::now();
            loop {
                let ended = is_done.recv_timeout(LOOK) != Err(RecvTimeoutError::Timeout);
                let worked = children.worked();
                let passed = looked.elapsed();
                looked += passed;
                let is_idle = worked < passed / IDLE_PART;
                total += if is_idle { passed } else { worked };
                if ended {
                    return total;
                }
            }
        });
        let result = run();
        drop(done);
        (result, watch.join().unwrap())
    })
}

#[derive(Default)]
struct Children {
    system: System,
    spent: HashMap<Pid, u64>,
}

impl Children {
    fn worked(&mut self) -> Duration {
        let kind = ProcessRefreshKind::nothing().without_tasks().with_cpu();
        _ = self
            .system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let own = Pid::from_u32(std::process::id());
        let processes = self.system.processes().iter();
        let below: Vec<(Pid, u64)> = processes
            .filter(|(pid, _)| **pid != own && self.is_below(**pid, own))
            .map(|(pid, process)| (*pid, process.accumulated_cpu_time()))
            .collect();
        let mut worked = 0;
        for (pid, spent) in below {
            let before = self.spent.insert(pid, spent).unwrap_or_default();
            worked += spent.saturating_sub(before);
        }
        Duration::from_millis(worked)
    }

    fn is_below(&self, pid: Pid, own: Pid) -> bool {
        let mut at = pid;
        for _ in 0..64 {
            match self.system.process(at).and_then(sysinfo::Process::parent) {
                Some(parent) if parent == own => return true,
                Some(parent) if parent != at => at = parent,
                _ => return false,
            }
        }
        false
    }
}
