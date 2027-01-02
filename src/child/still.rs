use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::process::{ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use nix::sys::signal::Signal;
use nix::unistd::{Pid, getpgid, getpgrp, getpid, getppid, getsid};
use sysinfo::{ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};

const LOOKS_AFTER: &str = "RASP_LOOKS_AFTER";
pub(crate) const STARTED_BY: &str = "RASP_STARTED_BY";
const LOOK_EVERY: Duration = Duration::from_millis(100);
pub(super) const SHORT_RUN: Duration = Duration::from_millis(500);
const MOST_ROUNDS: usize = 8;

static RUNS_TASKS: AtomicBool = AtomicBool::new(false);
static ATTENDANT: AtomicU32 = AtomicU32::new(0);
static REMEMBERED: Mutex<Vec<Process>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Process {
    id: Pid,
    parent: Pid,
    group: Pid,
    session: Pid,
    started: u64,
    status: ProcessStatus,
}

fn listed() -> (System, Vec<Process>) {
    let mut system = System::new();
    #[cfg(target_os = "linux")]
    if !super::proc_shows_own_numbers() {
        return (system, Vec::new());
    }
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    let number = |id: sysinfo::Pid| i32::try_from(id.as_u32()).ok().map(Pid::from_raw);
    let all = system.processes().iter().filter_map(|(id, found)| {
        let id = number(*id)?;
        Some(Process {
            id,
            parent: found.parent().and_then(number).unwrap_or(Pid::from_raw(0)),
            group: getpgid(Some(id)).ok()?,
            session: getsid(Some(id)).ok()?,
            started: found.start_time(),
            status: found.status(),
        })
    });
    let all = all.collect();
    (system, all)
}

fn below(top: Pid, all: &[Process], is_apart: impl Fn(&Process) -> bool) -> Vec<Process> {
    let mut ours = BTreeMap::from([(top, None)]);
    loop {
        let before = ours.len();
        for process in all {
            let leads = |id: Pid| id != top && ours.contains_key(&id);
            let is_ours = ours.contains_key(&process.parent)
                || leads(process.group)
                || leads(process.session);
            if is_ours && !ours.contains_key(&process.id) && !is_apart(process) {
                _ = ours.insert(process.id, Some(*process));
            }
        }
        if ours.len() == before {
            return ours.into_values().flatten().collect();
        }
    }
}

fn is_a_daemon(system: &mut System, process: &Process) -> bool {
    if process.session != process.id {
        return false;
    }
    let id = sysinfo::Pid::from_u32(process.id.as_raw().cast_unsigned());
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cmd(sysinfo::UpdateKind::Always),
    );
    system.process(id).is_some_and(|found| {
        let words = found.cmd().get(1..3);
        words.is_some_and(|words| words == ["daemon", "serve"])
    })
}

fn started_by(top: Pid, apart: Pid) -> (Vec<Process>, Vec<Process>) {
    let (mut system, all) = listed();
    let daemons: BTreeSet<Pid> = below(top, &all, |_| false)
        .iter()
        .filter(|process| is_a_daemon(&mut system, process))
        .map(|process| process.id)
        .collect();
    let ours = below(top, &all, |process| {
        process.id == apart || daemons.contains(&process.id)
    });
    (ours, all)
}

const fn is_gone(process: &Process) -> bool {
    matches!(process.status, ProcessStatus::Zombie | ProcessStatus::Dead)
}

const fn stands_still(process: &Process) -> bool {
    matches!(process.status, ProcessStatus::Stop)
}

fn send(processes: &[Process], signal: Signal) {
    let ids: Vec<Pid> = processes.iter().map(|process| process.id).collect();
    let is_the_same = |id: Pid| {
        let now = (getpgid(Some(id)).ok(), getsid(Some(id)).ok());
        processes
            .iter()
            .any(|process| process.id == id && now == (Some(process.group), Some(process.session)))
    };
    super::signal_all(&ids, is_the_same, signal);
}

fn halt_beyond_the_group(top: Pid, apart: Pid, halted: &mut Vec<Process>) {
    let Ok(group) = getpgid(Some(top)) else {
        return;
    };
    for _ in 0..MOST_ROUNDS {
        let (ours, _) = started_by(top, apart);
        let running: Vec<Process> = ours
            .into_iter()
            .filter(|process| {
                process.group != group
                    && !is_gone(process)
                    && !stands_still(process)
                    && !halted.iter().any(|known| known.id == process.id)
            })
            .collect();
        if running.is_empty() {
            return;
        }
        send(&running, Signal::SIGSTOP);
        halted.extend(running);
    }
}

fn halted_beyond_the_group(top: Pid, apart: Pid) -> Vec<Process> {
    let Ok(group) = getpgid(Some(top)) else {
        return Vec::new();
    };
    let (mut ours, _) = started_by(top, apart);
    ours.retain(|process| process.group != group && stands_still(process));
    ours
}

fn is_left_alone() -> bool {
    let (_, all) = listed();
    let (group, Ok(session)) = (getpgrp(), getsid(None)) else {
        return true;
    };
    let mut at = getppid();
    for _ in 0..all.len() {
        let Some(above) = all.iter().find(|process| process.id == at) else {
            return true;
        };
        if above.group != group {
            return above.session != session;
        }
        at = above.parent;
    }
    true
}

fn attendant() -> Pid {
    Pid::from_raw(ATTENDANT.load(Ordering::SeqCst).cast_signed())
}

pub(super) fn stand_still() {
    if is_left_alone() {
        return;
    }
    let mut halted = Vec::new();
    halt_beyond_the_group(getpid(), attendant(), &mut halted);
    drop(signal_hook::low_level::emulate_default_handler(
        signal_hook::consts::SIGTSTP,
    ));
    send(&halted, Signal::SIGCONT);
}

pub(crate) fn expect_tasks() {
    super::watch_signals();
    RUNS_TASKS.store(true, Ordering::SeqCst);
    if cfg!(target_os = "macos") {
        remember_what_runs();
    }
}

fn remember_what_runs() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    let look = || -> ! {
        loop {
            remember(&mut REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner));
            thread::sleep(LOOK_EVERY);
        }
    };
    ASKED.call_once(|| {
        drop(
            thread::Builder::new()
                .name("rasp-remembers".to_owned())
                .spawn(look),
        );
    });
}

fn remember(seen: &mut Vec<Process>) {
    let (_, all) = listed();
    let is = |one: &Process, other: &Process| (one.id, one.started) == (other.id, other.started);
    seen.retain(|known| all.iter().any(|process| is(known, process)));
    let (own, group, apart) = (getpid(), getpgrp(), attendant());
    for process in below(own, &all, |process| process.id == apart) {
        if process.group == group && !seen.iter().any(|known| is(known, &process)) {
            seen.push(process);
        }
    }
}

pub(super) fn attend_after(pause: Duration) {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        let attend = move || {
            thread::sleep(pause);
            drop(attend());
        };
        drop(
            thread::Builder::new()
                .name("rasp-attendant".to_owned())
                .spawn(attend),
        );
    });
}

fn attend() -> std::io::Result<()> {
    let _starting = super::STARTING.pass();
    if super::rasp_ends() {
        return Ok(());
    }
    let attendant = super::rasp()?
        .env(LOOKS_AFTER, std::process::id().to_string())
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    ATTENDANT.store(attendant.id(), Ordering::SeqCst);
    Ok(())
}

pub(crate) fn let_the_attendant_go() {
    let id = ATTENDANT.swap(0, Ordering::SeqCst);
    if id != 0 && crate::process_tree::is_a_child(id) {
        crate::process_tree::signal(id, rustix::process::Signal::KILL);
        _ = nix::sys::wait::waitpid(Pid::from_raw(id.cast_signed()), None);
    }
}

fn is_halted(top: Pid) -> bool {
    let mut system = System::new();
    let id = sysinfo::Pid::from_u32(top.as_raw().cast_unsigned());
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    system
        .process(id)
        .is_some_and(|found| found.status() == ProcessStatus::Stop)
}

pub(crate) fn look_after_tasks() -> Option<ExitCode> {
    let top = std::env::var(LOOKS_AFTER).ok()?.parse().ok()?;
    let top = Pid::from_raw(top);
    _ = nix::unistd::setsid();
    let mut halted = Vec::new();
    let mut halted_by_rasp = Vec::new();
    let mut was_halted = false;
    while getppid() == top {
        let now = is_halted(top);
        if now && !was_halted {
            halted_by_rasp = halted_beyond_the_group(top, getpid());
            halt_beyond_the_group(top, getpid(), &mut halted);
        } else if was_halted && !now {
            send(&std::mem::take(&mut halted), Signal::SIGCONT);
            halted_by_rasp.clear();
        }
        was_halted = now;
        thread::sleep(LOOK_EVERY);
    }
    halted.extend(halted_by_rasp);
    send(&halted, Signal::SIGCONT);
    Some(ExitCode::SUCCESS)
}

pub(super) struct Tasks {
    asked: Instant,
    known: Vec<Process>,
    were_told: bool,
}

const TIME_TO_TIDY: Duration = Duration::from_secs(1);
const TIME_OF_TASKS: Duration = Duration::from_secs(5);
const TIME_OF_TASKS_INSIDE: Duration = Duration::from_secs(2);

impl Tasks {
    pub(super) fn now(signal: i32) -> Option<Self> {
        if !RUNS_TASKS.load(Ordering::SeqCst) {
            return None;
        }
        let mut tasks = Self {
            asked: Instant::now(),
            known: running(),
            were_told: false,
        };
        if signal == signal_hook::consts::SIGTERM {
            tasks.ask_to_end();
        }
        Some(tasks)
    }

    fn ask_to_end(&mut self) {
        let group = getpgrp();
        let mine = self.known.iter().filter(|process| process.group == group);
        let mine: Vec<Process> = mine.copied().collect();
        send(&mine, Signal::SIGTERM);
        send(&mine, Signal::SIGCONT);
        self.were_told = true;
    }

    fn look(&mut self) {
        let (_, all) = listed();
        let fresh = running();
        self.known.retain(|known| {
            all.iter().any(|process| {
                (process.id, process.started) == (known.id, known.started) && !is_gone(process)
            })
        });
        for process in fresh {
            if !self.known.iter().any(|known| known.id == process.id) {
                self.known.push(process);
            }
        }
    }

    pub(super) fn end(mut self) {
        let patience = if crate::pipeline::is_inside_a_run() {
            TIME_OF_TASKS_INSIDE
        } else {
            TIME_OF_TASKS
        };
        loop {
            self.look();
            if self.known.is_empty() {
                return;
            }
            if self.asked.elapsed() >= patience {
                break;
            }
            if !self.were_told && self.asked.elapsed() >= TIME_TO_TIDY {
                self.ask_to_end();
            }
            thread::sleep(Duration::from_millis(20));
        }
        for _ in 0..MOST_ROUNDS {
            send(&self.known, Signal::SIGKILL);
            thread::sleep(Duration::from_millis(5));
            self.look();
            if self.known.is_empty() {
                return;
            }
        }
    }
}

fn running() -> Vec<Process> {
    let own = getpid();
    let (mut ours, all) = started_by(own, attendant());
    let Some(rasp) = all.iter().find(|process| process.id == own) else {
        return ours;
    };
    let lost: Vec<Process> = all
        .iter()
        .filter(|process| {
            process.group == rasp.group
                && process.id != process.group
                && process.started >= rasp.started
                && !is_gone(process)
                && !ours
                    .iter()
                    .chain([rasp])
                    .any(|known| [process.id, process.parent].contains(&known.id))
        })
        .copied()
        .collect();
    let lost = of_our_tasks(lost);
    for process in lost {
        let with_it = below(process.id, &all, |_| false);
        for process in std::iter::once(process).chain(with_it) {
            if !ours.iter().any(|known| known.id == process.id) {
                ours.push(process);
            }
        }
    }
    ours.retain(|process| !is_gone(process));
    ours
}

fn of_our_tasks(mut lost: Vec<Process>) -> Vec<Process> {
    if lost.is_empty() {
        return lost;
    }
    let number = |process: &Process| sysinfo::Pid::from_u32(process.id.as_raw().cast_unsigned());
    let ids: Vec<sysinfo::Pid> = lost.iter().map(number).collect();
    let mut system = System::new();
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&ids),
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_environ(sysinfo::UpdateKind::Always),
    );
    let mark = format!("{STARTED_BY}={}", std::process::id());
    let remembered = REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
    lost.retain(|process| {
        system
            .process(number(process))
            .is_some_and(|found| is_ours(process, found.environ(), &mark, &remembered))
    });
    lost
}

fn is_ours(process: &Process, set: &[OsString], mark: &str, remembered: &[Process]) -> bool {
    let was_seen = || {
        let mut remembered = remembered.iter();
        remembered.any(|known| (known.id, known.started) == (process.id, process.started))
    };
    set.iter().any(|set| *set == *mark) || set.is_empty() && was_seen()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(id: i32, started: u64) -> Process {
        Process {
            id: Pid::from_raw(id),
            parent: Pid::from_raw(1),
            group: Pid::from_raw(5),
            session: Pid::from_raw(5),
            started,
            status: ProcessStatus::Run,
        }
    }

    #[test]
    fn a_program_that_hides_its_variables_is_ours_only_when_it_ran_below_rasp() {
        let (mark, seen) = ("RASP_STARTED_BY=5", [process(7, 100)]);
        let is = |process: &Process, set: &[&str]| {
            let set: Vec<OsString> = set.iter().map(OsString::from).collect();
            is_ours(process, &set, mark, &seen)
        };
        assert!(is(&process(8, 100), &["A=1", mark]));
        assert!(is(&process(7, 100), &[]));
        assert!(!is(&process(7, 101), &[]), "the number was used again");
        assert!(!is(&process(8, 100), &[]), "never seen below rasp");
        assert!(!is(&process(7, 100), &["A=1"]), "started by another");
    }

    #[test]
    fn what_runs_below_rasp_is_remembered_after_its_parent_ended() {
        let mut shell = std::process::Command::new("sh")
            .args(["-c", "sleep 30 & echo $!; read line"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        let out = shell.stdout.as_mut().unwrap();
        _ = std::io::BufRead::read_line(&mut std::io::BufReader::new(out), &mut said).unwrap();
        let id = Pid::from_raw(said.trim().parse().unwrap());
        let mut seen = Vec::new();
        remember(&mut seen);
        drop(shell.stdin.take());
        _ = shell.wait().unwrap();
        remember(&mut seen);
        let is_known = seen.iter().any(|process| process.id == id);
        nix::sys::signal::kill(id, Signal::SIGKILL).unwrap();
        assert!(is_known, "{id} is not in {seen:?}");
    }
}
