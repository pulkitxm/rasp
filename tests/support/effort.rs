use std::collections::BTreeSet;
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const LOOK_EVERY: Duration = Duration::from_secs(1);
const LOOKS_WITHOUT_WORK: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Endless {
    Works,
    Waits,
}

pub(crate) fn end_of(child: &mut Child, most_work: Duration) -> Result<ExitStatus, Endless> {
    let mut system = System::new();
    let mut looked = Instant::now();
    let mut before = None;
    let mut idle = 0;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Ok(status);
        }
        if looked.elapsed() >= LOOK_EVERY {
            looked = Instant::now();
            let worked = work_of(&mut system, Pid::from_u32(child.id()));
            idle = if before == Some(worked) { idle + 1 } else { 0 };
            before = Some(worked);
            let endless = if worked > most_work {
                Endless::Works
            } else if idle >= LOOKS_WITHOUT_WORK {
                Endless::Waits
            } else {
                continue;
            };
            drop(child.kill());
            drop(child.wait());
            return Err(endless);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn work_of(system: &mut System, first: Pid) -> Duration {
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks().with_cpu(),
    );
    let mut family = BTreeSet::from([first]);
    loop {
        let known = family.len();
        for (pid, process) in system.processes() {
            if process
                .parent()
                .is_some_and(|parent| family.contains(&parent))
            {
                _ = family.insert(*pid);
            }
        }
        if family.len() == known {
            break;
        }
    }
    let work = family
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(sysinfo::Process::accumulated_cpu_time)
        .sum();
    Duration::from_millis(work)
}
