use std::time::{Duration, Instant};

use rasp_crash::Work;

const TICK: Duration = Duration::from_millis(100);
const LONGEST_TICK: Duration = Duration::from_secs(1);
const MEMORY_EVERY: u32 = 2;
const LEAST_FREE_SHARE: u64 = 8;

pub(super) fn start() {
    #[cfg(unix)]
    drop(aborts::watch());
    drop(
        std::thread::Builder::new()
            .name("rasp-clock".to_owned())
            .spawn(clock),
    );
}

fn clock() -> ! {
    let mut awake = Duration::ZERO;
    let mut last = Instant::now();
    let mut seen: Vec<(Work, Duration)> = Vec::new();
    let mut memory = Memory::new();
    let mut tick = 0_u32;
    loop {
        std::thread::sleep(TICK);
        tick = tick.wrapping_add(1);
        let now = Instant::now();
        awake += now.duration_since(last).min(LONGEST_TICK);
        last = now;
        let open = rasp_crash::open();
        seen.retain(|(work, _)| open.contains(work));
        for work in &open {
            if !seen.iter().any(|(known, _)| known == work) {
                seen.push((work.clone(), awake));
            }
        }
        if let Some(limit) = crate::child::Limits::per_file(1).allowed() {
            let late = seen
                .iter()
                .find(|(work, since)| work.timed && awake.saturating_sub(*since) >= limit);
            if let Some((work, _)) = late {
                super::stopped_from_outside(
                    std::slice::from_ref(work),
                    &format!("it was not done after {}s", limit.as_secs()),
                );
            }
        }
        if tick.is_multiple_of(MEMORY_EVERY) && memory.runs_out() {
            super::stopped_from_outside(&open, "the memory ran out");
        }
    }
}

const fn nearly_full(total: u64, free: u64) -> bool {
    total > 0 && free.saturating_mul(LEAST_FREE_SHARE) <= total
}

struct Memory {
    system: sysinfo::System,
    own: Option<sysinfo::Pid>,
}

impl Memory {
    fn new() -> Self {
        Self {
            system: sysinfo::System::new(),
            own: sysinfo::get_current_pid().ok(),
        }
    }

    fn runs_out(&mut self) -> bool {
        self.system.refresh_memory();
        let (total, free) = self.system.cgroup_limits().map_or_else(
            || (self.system.total_memory(), self.system.available_memory()),
            |limits| (limits.total_memory, limits.free_memory),
        );
        let Some(own) = self.own.filter(|_| nearly_full(total, free)) else {
            return false;
        };
        _ = self.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[own]),
            false,
            sysinfo::ProcessRefreshKind::nothing().with_memory(),
        );
        self.system
            .process(own)
            .is_some_and(|process| process.memory().saturating_mul(2) > total)
    }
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
                        crate::crash::stopped_from_outside(
                            &rasp_crash::open(),
                            "it ran out of stack or memory",
                        );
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
    use super::nearly_full;

    #[test]
    fn memory_is_nearly_full_only_when_almost_none_is_left() {
        assert!(!nearly_full(0, 0));
        assert!(!nearly_full(16 << 30, 3 << 30));
        assert!(nearly_full(16 << 30, 1 << 30));
    }
}
