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
        if let Some(status) = status_of(child) {
            return Ok(status);
        }
        if looked.elapsed() >= LOOK_EVERY {
            looked = Instant::now();
            let family = family_of(&mut system, Pid::from_u32(child.id()));
            let worked = work_of(&system, &family);
            idle = if before == Some(worked) { idle + 1 } else { 0 };
            before = Some(worked);
            let endless = if worked > most_work {
                Endless::Works
            } else if idle >= LOOKS_WITHOUT_WORK {
                Endless::Waits
            } else {
                continue;
            };
            end_all(&mut system, child);
            return Err(endless);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn status_of(child: &mut Child) -> Option<ExitStatus> {
    child.try_wait().unwrap_or_else(|error| panic!("{error}"))
}

fn family_of(system: &mut System, first: Pid) -> BTreeSet<Pid> {
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks().with_cpu(),
    );
    let mut family = BTreeSet::from([first]);
    loop {
        let known = family.len();
        let children: Vec<Pid> = system
            .processes()
            .iter()
            .filter(|(_, process)| process.parent().is_some_and(|pid| family.contains(&pid)))
            .map(|(pid, _)| *pid)
            .collect();
        family.extend(children);
        if family.len() == known {
            return family;
        }
    }
}

fn work_of(system: &System, family: &BTreeSet<Pid>) -> Duration {
    let work = family
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(sysinfo::Process::accumulated_cpu_time)
        .sum();
    Duration::from_millis(work)
}

fn end_all(system: &mut System, child: &mut Child) {
    let first = Pid::from_u32(child.id());
    let family = family_of(system, first);
    for pid in family.iter().filter(|pid| **pid != first) {
        if let Some(process) = system.process(*pid) {
            _ = process.kill();
        }
    }
    drop(child.kill());
    drop(child.wait());
}
