use std::collections::BTreeMap;
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const LOOK_EVERY: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_millis(20);
const LOOKS_AT_REST: u32 = 300;
const REST: u32 = 20;

type Family = BTreeMap<Pid, u64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Endless {
    Works,
    Waits,
}

pub(crate) fn end_of(child: &mut Child, most_work: Duration) -> Result<ExitStatus, Endless> {
    end_with(child, most_work, LOOKS_AT_REST)
}

pub(crate) fn end_with(
    child: &mut Child,
    most_work: Duration,
    looks_at_rest: u32,
) -> Result<ExitStatus, Endless> {
    let mut system = System::new();
    let mut pause = Duration::from_millis(1);
    let mut looked = Instant::now();
    let mut before = Family::new();
    let mut work = Duration::ZERO;
    let mut at_rest = 0;
    loop {
        if let Some(status) = status_of(child) {
            return Ok(status);
        }
        let passed = looked.elapsed();
        if passed >= LOOK_EVERY {
            looked = Instant::now();
            let family = family_of(&mut system, Pid::from_u32(child.id()));
            let more = work_between(&before, &family);
            before = family;
            work += more;
            at_rest = if more < passed / REST { at_rest + 1 } else { 0 };
            let endless = if work > most_work {
                Endless::Works
            } else if at_rest >= looks_at_rest {
                Endless::Waits
            } else {
                continue;
            };
            end_all(&mut system, child);
            return Err(endless);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

fn status_of(child: &mut Child) -> Option<ExitStatus> {
    child.try_wait().unwrap_or_else(|error| panic!("{error}"))
}

fn family_of(system: &mut System, first: Pid) -> Family {
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks().with_cpu(),
    );
    let work = system
        .process(first)
        .map_or(0, sysinfo::Process::accumulated_cpu_time);
    let mut family = Family::from([(first, work)]);
    loop {
        let known = family.len();
        let children: Family = system
            .processes()
            .iter()
            .filter(|(_, process)| {
                process
                    .parent()
                    .filter(|pid| family.contains_key(pid))
                    .and_then(|pid| system.process(pid))
                    .is_some_and(|parent| parent.start_time() <= process.start_time())
            })
            .map(|(pid, process)| (*pid, process.accumulated_cpu_time()))
            .collect();
        family.extend(children);
        if family.len() == known {
            return family;
        }
    }
}

fn work_between(before: &Family, now: &Family) -> Duration {
    let work = now
        .iter()
        .map(|(pid, work)| {
            let known = before.get(pid).copied().filter(|known| known <= work);
            work - known.unwrap_or(0)
        })
        .sum();
    Duration::from_millis(work)
}

fn end_all(system: &mut System, child: &mut Child) {
    let first = Pid::from_u32(child.id());
    let family = family_of(system, first);
    for pid in family.keys().filter(|pid| **pid != first) {
        if let Some(process) = system.process(*pid) {
            _ = process.kill();
        }
    }
    drop(child.kill());
    drop(child.wait());
}
