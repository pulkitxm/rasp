use std::time::{Duration, Instant};

use rasp_crash::Work;

const TICK: Duration = Duration::from_millis(100);
const LONGEST_TICK: Duration = Duration::from_secs(1);
const MEMORY_EVERY: u32 = 2;
const LEAST_FREE_SHARE: u64 = 8;
const LEAST_GROWTH: u64 = 256 << 20;

pub(super) fn start() {
    #[cfg(unix)]
    drop(aborts::watch());
    drop(
        std::thread::Builder::new()
            .name("rasp-clock".to_owned())
            .spawn(clock),
    );
}

struct Seen {
    work: Work,
    at: Duration,
    memory: u64,
}

fn clock() -> ! {
    let mut awake = Duration::ZERO;
    let mut last = Instant::now();
    let mut seen: Vec<Seen> = Vec::new();
    let mut memory = Memory::new();
    let mut tick = 0_u32;
    loop {
        std::thread::sleep(TICK);
        tick = tick.wrapping_add(1);
        let now = Instant::now();
        awake += now.duration_since(last).min(LONGEST_TICK);
        last = now;
        let open = rasp_crash::open();
        seen.retain(|seen| open.contains(&seen.work));
        for work in &open {
            if !seen.iter().any(|known| known.work == *work) {
                seen.push(Seen {
                    work: work.clone(),
                    at: awake,
                    memory: memory.own,
                });
            }
        }
        if let Some(limit) = crate::child::Limits::per_file(1).allowed() {
            let late = seen
                .iter()
                .find(|seen| seen.work.timed && awake.saturating_sub(seen.at) >= limit);
            if let Some(late) = late {
                super::stopped_from_outside(
                    std::slice::from_ref(&late.work),
                    &format!("it was not done after {}s", limit.as_secs()),
                );
            }
        }
        if tick.is_multiple_of(MEMORY_EVERY) && !open.is_empty() {
            memory.refresh();
            let start = seen.iter().map(|seen| seen.memory).min();
            if start.is_some_and(|start| memory.runs_out_since(start)) {
                super::stopped_from_outside(&open, "the memory ran out");
            }
        }
    }
}

const fn nearly_full(total: u64, free: u64) -> bool {
    total > 0 && free.saturating_mul(LEAST_FREE_SHARE) <= total
}

struct Memory {
    system: sysinfo::System,
    pid: Option<sysinfo::Pid>,
    own: u64,
}

impl Memory {
    fn new() -> Self {
        let mut memory = Self {
            system: sysinfo::System::new(),
            pid: sysinfo::get_current_pid().ok(),
            own: 0,
        };
        memory.refresh();
        memory
    }

    fn refresh(&mut self) {
        let Some(pid) = self.pid else { return };
        _ = self.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[pid]),
            false,
            sysinfo::ProcessRefreshKind::nothing().with_memory(),
        );
        self.own = self.system.process(pid).map_or(0, sysinfo::Process::memory);
    }

    fn runs_out_since(&mut self, before: u64) -> bool {
        let grown = self.own.saturating_sub(before);
        if grown < LEAST_GROWTH {
            return false;
        }
        self.system.refresh_memory();
        let machine = (self.system.total_memory(), self.system.available_memory());
        let container = self.system.cgroup_limits().map(|limits| {
            (
                limits.total_memory,
                limits.total_memory.saturating_sub(limits.rss),
            )
        });
        [Some(machine), container]
            .into_iter()
            .flatten()
            .any(|(total, free)| used_up(total, free, self.own, grown))
    }
}

const fn used_up(total: u64, free: u64, own: u64, grown: u64) -> bool {
    nearly_full(total, free) && own.saturating_mul(2) > total && grown.saturating_mul(4) > total
}

#[cfg(unix)]
mod aborts {
    use std::io::{Read as _, Write as _};
    use std::os::fd::AsFd as _;
    use std::sync::mpsc::sync_channel;

    use nix::fcntl::{FcntlArg, OFlag, fcntl};
    use signal_hook::consts::SIGABRT;
    use signal_hook::low_level::pipe::register;

    pub(super) fn watch() -> std::io::Result<()> {
        let (mut told, tell) = std::io::pipe()?;
        let (drain, hold) = std::io::pipe()?;
        let mut full = hold.try_clone()?;
        _ = register(SIGABRT, tell)?;
        _ = fcntl(full.as_fd(), FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        while full.write(&[0; 4096]).is_ok() {}
        while full.write(&[0]).is_ok() {}
        _ = register(SIGABRT, hold)?;
        _ = fcntl(full.as_fd(), FcntlArg::F_SETFL(OFlag::empty()))?;
        let (ready, started) = sync_channel(0);
        drop(
            std::thread::Builder::new()
                .name("rasp-aborts".to_owned())
                .spawn(move || {
                    _ = ready.send(());
                    if told.read_exact(&mut [0]).is_ok() {
                        crate::crash::aborted();
                    }
                    let _open = (drain, full);
                    crate::crash::stay_here();
                })?,
        );
        _ = started.recv();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::used_up;

    const GIB: u64 = 1 << 30;

    #[test]
    fn only_a_file_that_eats_the_memory_uses_it_up() {
        assert!(used_up(16 * GIB, GIB, 14 * GIB, 13 * GIB));
        assert!(!used_up(16 * GIB, 3 * GIB, 13 * GIB, 12 * GIB));
        assert!(!used_up(16 * GIB, GIB, 14 * GIB, GIB));
        assert!(!used_up(16 * GIB, GIB, 4 * GIB, 4 * GIB));
        assert!(!used_up(0, 0, GIB, GIB));
    }
}
