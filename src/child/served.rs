use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, ErrorKind, Write as _};
use std::process::{ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::{GRACE, Limits, MEMORY_EVERY, MIB, Reason, Stopped, pause};
use crate::process_tree::ProcessTree;

pub(crate) struct Served {
    tool: &'static str,
    process: Arc<Mutex<Process>>,
    requests: Mutex<Option<ChildStdin>>,
    profile: Profile,
}

struct Process {
    tree: ProcessTree,
    killed: bool,
}

impl Process {
    fn kill(&mut self) {
        if matches!(self.tree.try_wait(), Ok(None)) {
            self.killed = true;
            self.tree.kill();
        }
    }
}

struct Watched {
    process: Arc<Mutex<Process>>,
    pid: u32,
    limits: Limits,
    since: Option<Instant>,
    stopped: Option<Reason>,
}

impl Watched {
    const fn is_running(&self) -> bool {
        self.since.is_some() && self.stopped.is_none()
    }

    fn ran_for(&self) -> Duration {
        self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    fn stop(&mut self, reason: Reason) {
        self.stopped = Some(reason);
        lock(&self.process).kill();
    }
}

pub(crate) struct Question {
    tool: &'static str,
    number: u64,
}

impl Question {
    pub(crate) fn start(&self) {
        if let Some(asked) = lock(&WATCHED).get_mut(&self.number) {
            asked.since = Some(Instant::now());
        }
        ASKED.notify_one();
    }

    pub(crate) fn finish(&self) -> Result<(), Stopped> {
        let asked = lock(&WATCHED).remove(&self.number);
        asked
            .and_then(|asked| asked.stopped)
            .map_or(Ok(()), |reason| {
                Err(Stopped {
                    tool: self.tool.to_owned(),
                    reason,
                    stdout: Vec::new(),
                })
            })
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        drop(lock(&WATCHED).remove(&self.number));
    }
}

const TIME_TO_START: Duration = Duration::from_secs(60);
const STOOD_STILL: Duration = Duration::from_secs(1);
const ROOM_TO_START: u64 = 1024;

impl Limits {
    pub(crate) const fn to_start() -> Self {
        Self {
            time: Some(TIME_TO_START),
            memory: None,
            since_output: false,
            leaves_nothing: false,
        }
    }

    pub(crate) fn enough_to_start(self) -> Self {
        Self {
            time: self.time.map(|time| time.max(TIME_TO_START)),
            memory: self.memory.map(|memory| memory.max(ROOM_TO_START)),
            ..self
        }
    }

    pub(crate) fn is_short(self) -> bool {
        self.time.is_some_and(|time| time < Duration::from_secs(10))
    }
}

static WATCHED: Mutex<BTreeMap<u64, Watched>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Served {
    pub(crate) fn start(
        command: &mut Command,
        tool: &'static str,
    ) -> std::io::Result<(Self, BufReader<ChildStdout>)> {
        if let Err(reason) = keep_watch() {
            let reason = format!("rasp cannot watch its limits: {reason}");
            return Err(std::io::Error::other(reason));
        }
        let profile = Profile::of(command);
        _ = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut tree = crate::tools::managed::spawn_now(command)?;
        let pipes = tree.take_stdin().zip(tree.take_stdout());
        let Some((requests, replies)) = pipes else {
            tree.kill();
            return Err(ErrorKind::BrokenPipe.into());
        };
        let process = Process {
            tree,
            killed: false,
        };
        let served = Self {
            tool,
            process: Arc::new(Mutex::new(process)),
            requests: Mutex::new(Some(requests)),
            profile,
        };
        Ok((served, BufReader::new(replies)))
    }

    pub(crate) fn question(&self, limits: Limits) -> Question {
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        let number = NUMBERS.fetch_add(1, Ordering::Relaxed);
        let watched = Watched {
            process: Arc::clone(&self.process),
            pid: lock(&self.process).tree.id(),
            limits,
            since: None,
            stopped: None,
        };
        drop(lock(&WATCHED).insert(number, watched));
        Question {
            tool: self.tool,
            number,
        }
    }

    pub(crate) fn send(&self, request: &[u8]) -> std::io::Result<()> {
        lock(&self.requests)
            .as_mut()
            .ok_or(ErrorKind::BrokenPipe)?
            .write_all(request)
    }

    pub(crate) fn end(&self) -> std::io::Result<ExitStatus> {
        let asked = Instant::now();
        drop(lock(&self.requests).take());
        let ended = loop {
            let status = lock(&self.process).tree.try_wait();
            match status {
                Ok(None) if asked.elapsed() < GRACE => thread::sleep(pause(asked.elapsed())),
                Ok(None) => lock(&self.process).kill(),
                Ok(Some(status)) => break Ok(status),
                Err(error) => break Err(error),
            }
        };
        if lock(&self.process).killed {
            Profile::remove(&self.profile);
        }
        ended
    }
}

fn keep_watch() -> Result<(), String> {
    static WATCHING: OnceLock<Result<(), String>> = OnceLock::new();
    let start = || {
        let thread = thread::Builder::new().name("rasp-limits".to_owned());
        let started = thread.spawn(|| watch());
        started.map(drop).map_err(|error| error.to_string())
    };
    WATCHING.get_or_init(start).clone()
}

fn watch() -> ! {
    let mut due = Instant::now();
    loop {
        let mut all = lock(&WATCHED);
        while !all.values().any(Watched::is_running) {
            all = ASKED.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
        leave_out(&mut all, due.elapsed());
        let looked = Instant::now();
        let mut left = MEMORY_EVERY;
        for asked in all.values_mut().filter(|asked| asked.is_running()) {
            if let Some(limit) = asked.limits.time {
                match limit.checked_sub(asked.ran_for()) {
                    Some(rest) if !rest.is_zero() => left = left.min(rest),
                    _ => asked.stop(Reason::Time(limit)),
                }
            }
        }
        let long: BTreeSet<u32> = all
            .values()
            .filter(|asked| asked.is_running() && asked.limits.memory.is_some())
            .filter(|asked| asked.ran_for() >= MEMORY_EVERY)
            .map(|asked| asked.pid)
            .collect();
        drop(all);
        stop_the_large(&long);
        due = looked + left;
        thread::sleep(left);
    }
}

fn leave_out(all: &mut BTreeMap<u64, Watched>, late: Duration) {
    if late < STOOD_STILL {
        return;
    }
    let now = Instant::now();
    for since in all.values_mut().filter_map(|asked| asked.since.as_mut()) {
        *since = (*since + late).min(now);
    }
}

fn stop_the_large(long: &BTreeSet<u32>) {
    if long.is_empty() {
        return;
    }
    #[cfg(target_os = "linux")]
    if !super::proc_shows_own_numbers() {
        return;
    }
    let pids: Vec<_> = long.iter().copied().map(sysinfo::Pid::from_u32).collect();
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&pids),
        true,
        sysinfo::ProcessRefreshKind::nothing()
            .without_tasks()
            .with_memory(),
    );
    for asked in lock(&WATCHED).values_mut() {
        let used = system
            .process(sysinfo::Pid::from_u32(asked.pid))
            .map_or(0, sysinfo::Process::memory);
        if asked.is_running()
            && let Some(limit) = asked.limits.memory
            && used > limit.saturating_mul(MIB)
        {
            asked.stop(Reason::Memory(limit));
        }
    }
}

#[cfg(not(coverage))]
struct Profile;

#[cfg(not(coverage))]
impl Profile {
    const fn of(_: &mut Command) -> Self {
        Self
    }

    const fn remove(_: &Self) {}
}

#[cfg(coverage)]
struct Profile(Option<(std::path::PathBuf, String)>);

#[cfg(coverage)]
impl Profile {
    fn of(command: &mut Command) -> Self {
        static HELPERS: AtomicU64 = AtomicU64::new(0);
        Self((|| {
            let pattern = std::path::absolute(std::env::var_os("LLVM_PROFILE_FILE")?).ok()?;
            let name = pattern.file_name()?.to_str()?;
            let kept = name.split('%').next()?.trim_end_matches(".profraw");
            let number = HELPERS.fetch_add(1, Ordering::Relaxed);
            let own = format!("{kept}{}-helper{number}-", std::process::id());
            let folder = pattern.parent()?.to_path_buf();
            let file = folder.join(format!("{own}%p-%m.profraw"));
            _ = command.env("LLVM_PROFILE_FILE", file);
            Some((folder, own))
        })())
    }

    fn remove(profile: &Self) {
        let Some((folder, own)) = &profile.0 else {
            return;
        };
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(own) {
                drop(std::fs::remove_file(entry.path()));
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::collections::BTreeMap;
    use std::process::Command;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::{Limits, ROOM_TO_START, Served, TIME_TO_START, WATCHED, Watched, leave_out};

    fn served(program: &str, argument: &str) -> std::io::Result<Served> {
        let mut command = Command::new(program);
        Served::start(command.arg(argument), "test").map(|(served, _)| served)
    }

    #[test]
    fn a_question_that_needs_the_start_gets_at_least_its_limits() {
        let enough = |time, memory| {
            let limits = Limits {
                time,
                memory,
                since_output: false,
                leaves_nothing: false,
            }
            .enough_to_start();
            (limits.time, limits.memory)
        };
        let (time, room) = (TIME_TO_START, ROOM_TO_START);
        let second = Duration::from_secs(1);
        assert_eq!(enough(Some(second), Some(1)), (Some(time), Some(room)));
        let more = (Some(time * 2), Some(room * 2));
        assert_eq!(enough(more.0, more.1), more);
        assert_eq!(enough(None, None), (None, None));
    }

    #[test]
    fn a_process_ends_by_itself_and_one_that_hangs_is_killed() {
        let ended = served("cat", "-").unwrap().end().unwrap();
        assert!(ended.success(), "{ended}");
        let asked = Instant::now();
        let hangs = served("sleep", "60").unwrap();
        let ended = hangs.end().unwrap();
        assert!(ended.to_string().contains("signal: 9"), "{ended}");
        assert!(asked.elapsed() < Duration::from_secs(10));
        assert_eq!(hangs.end().unwrap(), ended);
    }

    #[test]
    fn only_the_question_that_took_too_long_is_told_so() {
        let process = served("sleep", "60").unwrap();
        let ask = |time| {
            let limits = Limits {
                time: Some(time),
                memory: None,
                since_output: false,
                leaves_nothing: false,
            };
            let question = process.question(limits);
            question.start();
            process.wait_for_the_end();
            question.finish()
        };
        std::thread::scope(|scope| {
            let patient = scope.spawn(|| ask(Duration::from_secs(60)));
            let hasty = ask(Duration::from_millis(50)).unwrap_err();
            assert!(hasty.ran_out_of_time());
            patient.join().unwrap().unwrap();
        });
    }

    #[test]
    fn the_time_of_a_question_counts_from_its_start() {
        let process = served("cat", "-").unwrap();
        let limits = Limits {
            time: Some(Duration::from_millis(200)),
            memory: None,
            since_output: false,
            leaves_nothing: false,
        };
        let (early, late) = (process.question(limits), process.question(limits));
        early.start();
        process.wait_for_the_end();
        assert!(early.finish().is_err());
        late.finish().unwrap();
    }

    #[test]
    fn the_time_in_which_rasp_stood_still_is_not_the_time_of_a_question() {
        let process = served("sleep", "60").unwrap();
        let limits = Limits {
            time: Some(Duration::from_secs(2)),
            memory: None,
            since_output: false,
            leaves_nothing: false,
        };
        let question = process.question(limits);
        question.start();
        let nobody_looks = super::lock(&WATCHED);
        std::thread::sleep(Duration::from_secs(3));
        drop(nobody_looks);
        std::thread::sleep(Duration::from_millis(300));
        question.finish().unwrap();
        let question = process.question(limits);
        question.start();
        process.wait_for_the_end();
        assert!(question.finish().unwrap_err().ran_out_of_time());
    }

    #[test]
    fn a_question_never_starts_in_the_future() {
        let served = served("cat", "-").unwrap();
        let late = Duration::from_secs(5);
        let watched = |since| Watched {
            process: Arc::clone(&served.process),
            pid: 0,
            limits: Limits::to_start(),
            since,
            stopped: None,
        };
        let before = Instant::now().checked_sub(late * 2).unwrap();
        let after = Instant::now();
        let all = [Some(before), Some(after), None].map(watched);
        let mut all: BTreeMap<_, _> = (0..).zip(all).collect();
        leave_out(&mut all, late);
        assert_eq!(all[&0].since, Some(before + late));
        assert!(all[&1].since.unwrap() <= Instant::now());
        assert!(all[&2].since.is_none());
    }

    impl Served {
        fn wait_for_the_end(&self) {
            while matches!(super::lock(&self.process).tree.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}
