use rasp_cfamily::budget::Spent;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{
    Mutex, MutexGuard, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
    TryLockError,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::confined::Confined;
mod listen;

use crate::process_tree::ProcessTree;
#[cfg(unix)]
use crate::process_tree::{ask_to_end, kill_group, signal};

const SPAWNED: &str = "RASP_SPAWNED_BY_RASP";

pub(crate) fn rasp() -> std::io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    _ = command.env(SPAWNED, "1");
    crate::crash::forget_restarts(&mut command);
    Ok(command)
}

struct Gate(RwLock<()>);

static STARTING: Gate = Gate(RwLock::new(()));

const LONGEST_START: Duration = Duration::from_secs(5);
#[cfg(unix)]
const LONGEST_START_AT_AN_END: Duration = Duration::from_secs(1);

impl Gate {
    fn pass(&self) -> RwLockReadGuard<'_, ()> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self, patience: Duration) -> Option<RwLockWriteGuard<'_, ()>> {
        rasp_write::lock_within(&self.0, patience)
    }
}

pub(crate) fn stop_starting() -> Option<RwLockWriteGuard<'static, ()>> {
    STARTING.close(LONGEST_START)
}

#[cfg(target_os = "linux")]
pub(crate) fn end_with_parent() {
    if std::env::var_os(SPAWNED).is_some() {
        _ = nix::sys::prctl::set_pdeathsig(nix::sys::signal::Signal::SIGTERM);
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) const fn end_with_parent() {}

pub(crate) struct Finished {
    pub(crate) status: ExitStatus,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

pub(crate) enum Outcome {
    Answered(Vec<u8>),
    Ended(Finished),
    Missing,
    TimedOut,
    Failed(String),
}

pub(crate) fn ask(script: &str, command: impl FnOnce(&str) -> Command, limit: Duration) -> Outcome {
    let word = format!("{:016x}", random());
    let mark = format!("rasp-{word}");
    let mut command = command(&script.replace("MARK", &format!("\"rasp-\" + \"{word}\"")));
    _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    watch_signals();
    let tool = tool_name(Path::new(command.get_program()));
    let slot = admit(&tool, false, 0);
    let mut child = match start(&mut command, None, slot) {
        Ok(child) => child,
        Err(error) if error.kind() == ErrorKind::NotFound => return Outcome::Missing,
        Err(error) => return Outcome::Failed(error.to_string()),
    };
    let outcome = listen::to(&mut child, mark.as_bytes(), limit).unwrap_or_else(|error| {
        child.kill();
        Outcome::Failed(error.to_string())
    });
    release(slot);
    outcome
}

pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut bytes));
        }
        bytes
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) time: Option<Duration>,
    pub(crate) memory: Option<u64>,
}

static LIMITS: OnceLock<crate::config::Limits> = OnceLock::new();

struct Running {
    pid: Option<u32>,
    tool: String,
    filter: bool,
    rss: u64,
}

static RUNNING: Mutex<BTreeMap<u64, Running>> = Mutex::new(BTreeMap::new());

static UNLIMITED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

#[cfg(unix)]
pub(crate) fn private_temp_folder() -> std::io::Result<tempfile::TempDir> {
    use std::os::unix::fs::PermissionsExt as _;
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
}

#[cfg(not(unix))]
pub(crate) fn private_temp_folder() -> std::io::Result<tempfile::TempDir> {
    tempfile::tempdir()
}

#[cfg(target_os = "linux")]
static SCRATCH: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

#[cfg(target_os = "linux")]
pub(crate) fn scratch() -> Vec<PathBuf> {
    let folders = SCRATCH.lock().unwrap_or_else(PoisonError::into_inner);
    folders.iter().cloned().collect()
}

#[cfg(not(target_os = "linux"))]
pub(crate) const fn scratch() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub(crate) struct Scratch(tempfile::TempDir);

#[cfg(target_os = "linux")]
impl Scratch {
    pub(crate) fn new() -> std::io::Result<Self> {
        watch_signals();
        let mut folders = SCRATCH.lock().unwrap_or_else(PoisonError::into_inner);
        if rasp_ends() {
            drop(folders);
            crate::crash::stay_here();
        }
        let folder = private_temp_folder()?;
        _ = folders.insert(folder.path().to_path_buf());
        drop(folders);
        Ok(Self(folder))
    }

    pub(crate) fn path(&self) -> &Path {
        self.0.path()
    }
}

#[cfg(target_os = "linux")]
impl Drop for Scratch {
    fn drop(&mut self) {
        let mut folders = SCRATCH.lock().unwrap_or_else(PoisonError::into_inner);
        drop(std::fs::remove_dir_all(self.0.path()));
        _ = folders.remove(self.0.path());
    }
}

static ENDING: AtomicBool = AtomicBool::new(false);

pub(crate) fn rasp_ends() -> bool {
    ENDING.load(Ordering::SeqCst)
}

static COMPANIONS: Mutex<BTreeMap<u32, PathBuf>> = Mutex::new(BTreeMap::new());

static PEAKS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

static SLOTS: AtomicU64 = AtomicU64::new(0);

const MIB: u64 = 1024 * 1024;

const LEAST: u64 = 600 * MIB;

const LEAST_JAVA: u64 = 2300 * MIB;

const GRACE: Duration = Duration::from_secs(2);

const ADMIT_EVERY: Duration = Duration::from_millis(20);

const MEMORY_EVERY: Duration = Duration::from_millis(100);

pub(crate) fn run_unless(
    command: &mut Command,
    cancelled: &AtomicBool,
) -> std::io::Result<Option<Finished>> {
    run_with_input(command, Stdio::null(), cancelled)
}

pub(crate) fn run_with_input(
    command: &mut Command,
    input: Stdio,
    cancelled: &AtomicBool,
) -> std::io::Result<Option<Finished>> {
    let starting = STARTING.pass();
    let mut child = ProcessTree::foreground(
        command
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    drop(starting);
    let stdout = drain(child.take_stdout());
    let stderr = drain(child.take_stderr());
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if cancelled.load(Ordering::Acquire) {
            end(&mut child)?;
            break None;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok(status.map(|status| Finished {
        status,
        stdout,
        stderr,
    }))
}

fn end(child: &mut ProcessTree) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGTERM,
        );
        let asked = Instant::now();
        while asked.elapsed() < GRACE {
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    child.kill();
    Ok(())
}

#[cfg(not(target_os = "linux"))]
const SCAN_SHARE: u32 = 20;

pub(crate) fn configure(limits: crate::config::Limits) {
    _ = LIMITS.set(limits);
}

impl Limits {
    pub(crate) fn per_file(files: usize) -> Self {
        let configured = LIMITS.get().copied().unwrap_or_default();
        let files = u32::try_from(files.max(1)).unwrap_or(u32::MAX);
        Self {
            time: (configured.timeout > 0)
                .then(|| Duration::from_secs(configured.timeout).saturating_mul(files)),
            memory: (configured.memory > 0).then_some(configured.memory),
        }
    }

    pub(crate) fn per_batch(files: usize) -> Self {
        let (alone, all) = (Self::per_file(1), Self::per_file(files));
        let shared = alone
            .time
            .zip(all.time)
            .map(|(alone, all)| all.min(alone + all / 64));
        Self {
            time: shared,
            memory: all.memory,
        }
    }

    pub(crate) const fn duration(self) -> Option<Duration> {
        self.time
    }

    pub(crate) fn seconds(self) -> Option<u64> {
        self.time.map(|time| time.as_secs())
    }

    pub(crate) fn bounds(self) -> (Option<Duration>, Option<usize>) {
        let memory = self.memory.map(|memory| memory.saturating_mul(MIB));
        (
            self.time,
            memory.map(|memory| usize::try_from(memory).unwrap_or(usize::MAX)),
        )
    }

    pub(crate) fn out_of_memory(self, tool: &str) -> anyhow::Error {
        Stopped {
            tool: tool.to_owned(),
            reason: Reason::Memory(self.memory.unwrap_or_default()),
        }
        .into()
    }

    pub(crate) fn times(self, factor: u32) -> Option<Duration> {
        self.time.map(|time| time.saturating_mul(factor))
    }

    pub(crate) fn within(self, left: Option<Duration>) -> Self {
        Self {
            time: self
                .time
                .map(|time| left.map_or(time, |left| time.min(left))),
            memory: self.memory,
        }
    }

    pub(crate) fn timed_out(self, program: &Path) -> anyhow::Error {
        Stopped {
            tool: tool_name(program),
            reason: Reason::Time(self.time.unwrap_or_default()),
        }
        .into()
    }
}

fn tool_name(program: &Path) -> String {
    program
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

#[derive(Debug, Clone)]
pub(crate) struct Stopped {
    tool: String,
    reason: Reason,
}

#[derive(Debug, Clone, Copy)]
enum Reason {
    Time(Duration),
    Memory(u64),
    Depth,
}

impl Stopped {
    pub(crate) fn nested_too_deeply(tool: &str) -> anyhow::Error {
        Self {
            tool: tool.to_owned(),
            reason: Reason::Depth,
        }
        .into()
    }

    pub(crate) fn new(tool: &str, spent: Spent) -> Option<Self> {
        let reason = match spent {
            Spent::Time(limit) => Reason::Time(limit),
            Spent::Memory(limit) => Reason::Memory(limit),
            Spent::Nesting => return None,
        };
        Some(Self {
            tool: tool.to_owned(),
            reason,
        })
    }

    pub(crate) const fn ran_out_of_time(&self) -> bool {
        matches!(self.reason, Reason::Time(_))
    }
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.reason {
            Reason::Time(limit) => write!(f, "{} timed out after {}s", self.tool, limit.as_secs()),
            Reason::Memory(limit) => {
                write!(f, "{} used more than {limit} MiB of memory", self.tool)
            }
            Reason::Depth => write!(f, "the code is nested too deeply for {}", self.tool),
        }
    }
}

impl std::error::Error for Stopped {}

pub(crate) fn blame(error: anyhow::Error, tool: &str, program: &Path) -> anyhow::Error {
    if error.is::<Stopped>() {
        error.context(format!("{tool} did not finish"))
    } else {
        error.context(format!("cannot run {}", program.display()))
    }
}

pub(crate) fn output(
    command: &mut Command,
    stdin: Option<&str>,
    limits: Limits,
) -> anyhow::Result<Output> {
    timed_output(command, stdin, limits).0
}

pub(crate) fn timed_output(
    command: &mut Command,
    stdin: Option<&str>,
    limits: Limits,
) -> (anyhow::Result<Output>, Duration) {
    _ = command
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run_within(command, stdin, None, limits)
}

#[cfg(target_os = "linux")]
pub(crate) fn output_confined(
    command: &mut Command,
    confined: &Confined,
    limits: Limits,
) -> anyhow::Result<Output> {
    _ = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    run_within(command, None, Some(confined), limits).0
}

fn run_within(
    command: &mut Command,
    stdin: Option<&str>,
    confined: Option<&Confined>,
    limits: Limits,
) -> (anyhow::Result<Output>, Duration) {
    crate::tools::cache_home::give(command);
    watch_signals();
    let tool = tool_name(Path::new(command.get_program()));
    let mut needed = 0;
    loop {
        let slot = admit(&tool, stdin.is_some(), needed);
        let timer = crate::timings::Timer::start();
        let started = Instant::now();
        let ended = attempt(command, stdin, confined, limits, slot, &tool);
        let running = started.elapsed();
        if ended.is_ok() {
            timer.tool(&tool, command);
        }
        let result = match ended {
            Ok(Ok(output)) => Ok(output),
            Ok(Err(End::Crowded(rss))) => {
                needed = needed.max(rss);
                continue;
            }
            Ok(Err(End::Stopped(reason))) => Err(Stopped { tool, reason }.into()),
            Err(error) => Err(error.into()),
        };
        return (result, running);
    }
}

pub(crate) fn unlimited(command: &mut Command) -> std::io::Result<Output> {
    _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    watch_signals();
    let starting = STARTING.pass();
    let mut child = ProcessTree::foreground(command)?;
    let running = || UNLIMITED.lock().unwrap_or_else(PoisonError::into_inner);
    _ = running().insert(child.id());
    drop(starting);
    let stdout = drain(child.take_stdout());
    let stderr = drain(child.take_stderr());
    let status = child.wait();
    _ = running().remove(&child.id());
    stop_if_rasp_ends();
    Ok(Output {
        status: status?,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

pub(crate) fn converse<T: Send>(
    command: &mut Command,
    limits: Limits,
    talk: impl FnOnce(ChildStdin, BufReader<ChildStdout>) -> anyhow::Result<T> + Send,
) -> anyhow::Result<T> {
    _ = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::tools::cache_home::give(command);
    watch_signals();
    let tool = tool_name(Path::new(command.get_program()));
    let slot = admit(&tool, false, 0);
    let mut child = start(command, None, slot)?;
    let pipes = child.take_stdin().zip(child.take_stdout());
    let stderr = drain(child.take_stderr());
    let answered = AtomicBool::new(false);
    let (waited, talked) = thread::scope(|scope| {
        let talking = scope.spawn(|| {
            hold_broken_pipes();
            let talked = pipes.map(|(input, output)| talk(input, BufReader::new(output)));
            answered.store(true, Ordering::Release);
            talked
        });
        let waited = supervise(&mut child, limits, slot, &tool, Some(&answered));
        child.kill();
        (waited, talking.join().ok().flatten())
    });
    release(slot);
    let ended = Instant::now();
    while !stderr.is_finished() && ended.elapsed() < GRACE {
        thread::sleep(pause(ended.elapsed()));
    }
    let stderr = if stderr.is_finished() {
        stderr.join().unwrap_or_default()
    } else {
        Vec::new()
    };
    match (talked, waited?) {
        (Some(Ok(answer)), _) => Ok(answer),
        (_, Err(End::Stopped(reason))) => Err(Stopped { tool, reason }.into()),
        (Some(Err(error)), _) => match String::from_utf8_lossy(&stderr).trim() {
            "" => Err(error),
            said => Err(anyhow::anyhow!("{error:#}: {said}")),
        },
        (None, _) => Err(anyhow::anyhow!("{tool} stopped before it answered")),
    }
}

fn start(
    command: &mut Command,
    confined: Option<&Confined>,
    slot: u64,
) -> std::io::Result<ProcessTree> {
    let _starting = STARTING.pass();
    let mut spawn = || crate::tools::managed::spawn(command);
    let child = match confined {
        Some(confined) => confined.run(spawn),
        None => spawn(),
    }
    .inspect_err(|_| release(slot))?;
    if let Some(running) = RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_mut(&slot)
    {
        running.pid = Some(child.id());
        if rasp_ends() {
            kill_group(child.id());
        }
    }
    Ok(child)
}

fn attempt(
    command: &mut Command,
    stdin: Option<&str>,
    confined: Option<&Confined>,
    limits: Limits,
    slot: u64,
    tool: &str,
) -> std::io::Result<Result<Output, End>> {
    let mut child = start(command, confined, slot)?;
    let writer = stdin.zip(child.take_stdin()).map(|(text, mut pipe)| {
        let text = text.to_owned();
        thread::spawn(move || {
            hold_broken_pipes();
            pipe.write_all(text.as_bytes())
        })
    });
    let stdout = drain(child.take_stdout());
    let stderr = drain(child.take_stderr());
    let waited = supervise(&mut child, limits, slot, tool, None);
    if !matches!(waited, Ok(Ok(_))) {
        child.kill();
    }
    release(slot);
    if let Some(writer) = writer {
        drop(writer.join());
    }
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok(waited?.map(|status| Output {
        status,
        stdout,
        stderr,
    }))
}

enum End {
    Stopped(Reason),
    Crowded(u64),
}

fn pause(running: Duration) -> Duration {
    running
        .div_f32(10.0)
        .clamp(Duration::from_micros(500), Duration::from_millis(10))
}

fn supervise(
    child: &mut ProcessTree,
    limits: Limits,
    slot: u64,
    tool: &str,
    answered: Option<&AtomicBool>,
) -> std::io::Result<Result<ExitStatus, End>> {
    let started = Instant::now();
    let mut silent = None;
    let watched = limits.memory.is_some() || budget().is_some();
    let mut measured = started;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Ok(status));
        }
        if answered.is_some_and(|answered| answered.load(Ordering::Acquire))
            && silent.get_or_insert_with(Instant::now).elapsed() >= GRACE
        {
            child.kill();
        }
        if let Some(limit) = limits.time.filter(|limit| started.elapsed() >= *limit) {
            return Ok(Err(End::Stopped(Reason::Time(limit))));
        }
        if watched && measured.elapsed() >= MEMORY_EVERY {
            measured = Instant::now();
            let rss = group_memory(child.id());
            record(slot, tool, rss);
            if let Some(limit) = limits
                .memory
                .filter(|limit| rss > limit.saturating_mul(MIB))
            {
                return Ok(Err(End::Stopped(Reason::Memory(limit))));
            }
            if gives_way(slot) {
                return Ok(Err(End::Crowded(rss)));
            }
        }
        thread::sleep(pause(started.elapsed()));
    }
}

fn memory_only() -> sysinfo::ProcessRefreshKind {
    sysinfo::ProcessRefreshKind::nothing()
        .without_tasks()
        .with_memory()
}

#[cfg(target_os = "linux")]
fn process_ids() -> Vec<u32> {
    std::fs::read_dir("/proc").map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
                .collect()
        },
    )
}

#[cfg(target_os = "linux")]
fn group_memory(leader: u32) -> u64 {
    static LISTED: Mutex<Option<(Instant, Vec<u32>)>> = Mutex::new(None);
    let mut listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = listed
        .take()
        .filter(|(listed_at, _)| listed_at.elapsed() < MEMORY_EVERY)
        .unwrap_or_else(|| (Instant::now(), process_ids()));
    let members: Vec<sysinfo::Pid> = fresh
        .1
        .iter()
        .filter(|pid| in_group(**pid, leader))
        .map(|pid| sysinfo::Pid::from_u32(*pid))
        .collect();
    *listed = Some(fresh);
    drop(listed);
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&members),
        true,
        memory_only(),
    );
    members
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(sysinfo::Process::memory)
        .fold(0, u64::saturating_add)
}

#[cfg(not(target_os = "linux"))]
fn group_memory(leader: u32) -> u64 {
    struct Sample {
        system: sysinfo::System,
        stale_at: Instant,
    }
    static SAMPLE: Mutex<Option<Sample>> = Mutex::new(None);
    let mut slot = SAMPLE.lock().unwrap_or_else(PoisonError::into_inner);
    let sample = slot.get_or_insert_with(|| Sample {
        system: sysinfo::System::new(),
        stale_at: Instant::now(),
    });
    let started = Instant::now();
    if started >= sample.stale_at {
        _ = sample.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            memory_only(),
        );
        let spent = started.elapsed();
        sample.stale_at = started + MEMORY_EVERY.max(spent.saturating_mul(SCAN_SHARE));
    }
    let total = group_total(&sample.system, leader);
    drop(slot);
    total
}

#[cfg(unix)]
fn in_group(pid: u32, leader: u32) -> bool {
    let (Ok(pid), Ok(leader)) = (i32::try_from(pid), i32::try_from(leader)) else {
        return false;
    };
    nix::unistd::getpgid(Some(nix::unistd::Pid::from_raw(pid)))
        == Ok(nix::unistd::Pid::from_raw(leader))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn group_total(system: &sysinfo::System, leader: u32) -> u64 {
    system
        .processes()
        .iter()
        .filter(|(pid, _)| in_group(pid.as_u32(), leader))
        .map(|(_, process)| process.memory())
        .fold(0, u64::saturating_add)
}

fn family(system: &sysinfo::System, mut family: Vec<sysinfo::Pid>) -> Vec<sysinfo::Pid> {
    loop {
        let children: Vec<_> = system
            .processes()
            .iter()
            .filter(|(pid, process)| {
                process
                    .parent()
                    .is_some_and(|parent| family.contains(&parent))
                    && !family.contains(pid)
            })
            .map(|(pid, _)| *pid)
            .collect();
        if children.is_empty() {
            return family;
        }
        family.extend(children);
    }
}

#[cfg(windows)]
fn group_total(system: &sysinfo::System, leader: u32) -> u64 {
    family(system, vec![sysinfo::Pid::from_u32(leader)])
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(sysinfo::Process::memory)
        .fold(0, u64::saturating_add)
}

fn budget() -> Option<u64> {
    static BUDGET: OnceLock<Option<u64>> = OnceLock::new();
    *BUDGET.get_or_init(
        || match LIMITS.get().and_then(|limits| limits.total_memory) {
            Some(0) => None,
            Some(mib) => Some(mib.saturating_mul(MIB)),
            None => {
                let mut system = sysinfo::System::new();
                system.refresh_memory();
                let machine = Some(system.total_memory()).filter(|total| *total > 0)?;
                let container = system.cgroup_limits().map(|limits| limits.total_memory);
                Some(half_available(machine, container))
            }
        },
    )
}

fn half_available(machine: u64, container: Option<u64>) -> u64 {
    container
        .map_or(machine, |limit| limit.min(machine))
        .div_euclid(2)
}

fn gives_way(slot: u64) -> bool {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    let used = running
        .values()
        .map(|running| running.rss)
        .fold(0_u64, u64::saturating_add);
    let newest = running.iter().rfind(|(_, running)| running.filter);
    running.len() > 1
        && newest.is_some_and(|(newest, _)| *newest == slot)
        && budget().is_some_and(|budget| used > budget)
}

fn admit(tool: &str, filter: bool, needed: u64) -> u64 {
    let slot = SLOTS.fetch_add(1, Ordering::Relaxed);
    while !try_admit(slot, tool, filter, needed) {
        thread::sleep(ADMIT_EVERY);
    }
    slot
}

fn try_admit(slot: u64, tool: &str, filter: bool, needed: u64) -> bool {
    let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if rasp_ends() {
        return false;
    }
    let fitting = {
        let peaks = PEAKS.lock().unwrap_or_else(PoisonError::into_inner);
        let live: Vec<(&str, u64)> = running
            .values()
            .map(|running| (running.tool.as_str(), running.rss))
            .collect();
        fits(&live, &peaks, tool, needed, budget())
    };
    if fitting {
        drop(running.insert(
            slot,
            Running {
                pid: None,
                tool: tool.to_owned(),
                filter,
                rss: 0,
            },
        ));
    }
    drop(running);
    fitting
}

fn fits(
    live: &[(&str, u64)],
    peaks: &BTreeMap<String, u64>,
    tool: &str,
    needed: u64,
    budget: Option<u64>,
) -> bool {
    let Some(budget) = budget else {
        return true;
    };
    if live.is_empty() {
        return true;
    }
    let estimate = |tool: &str| {
        let least = if tool == "java" { LEAST_JAVA } else { LEAST };
        peaks.get(tool).copied().unwrap_or(0).max(least)
    };
    let reserved = live
        .iter()
        .map(|(tool, rss)| (*rss).max(estimate(tool)))
        .fold(0_u64, u64::saturating_add);
    reserved.saturating_add(estimate(tool).max(needed)) <= budget
}

fn record(slot: u64, tool: &str, rss: u64) {
    if let Some(running) = RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_mut(&slot)
    {
        running.rss = rss;
        if running.filter {
            return;
        }
    }
    _ = PEAKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(tool.to_owned())
        .and_modify(|peak| *peak = (*peak).max(rss))
        .or_insert(rss);
}

fn release(slot: u64) {
    drop(
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&slot),
    );
    stop_if_rasp_ends();
}

fn stop_if_rasp_ends() {
    if rasp_ends() {
        crate::crash::stay_here();
    }
}

fn end_the_running() {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    ENDING.store(true, Ordering::SeqCst);
    running
        .values()
        .filter_map(|running| running.pid)
        .for_each(kill_group);
    drop(running);
}

fn wait_for_the_starting() {
    let asked = Instant::now();
    while asked.elapsed() < GRACE && is_starting() {
        thread::sleep(Duration::from_millis(1));
    }
}

fn is_starting() -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .any(|running| running.pid.is_none())
}

fn random() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::hash::RandomState::new().build_hasher().finish()
}

fn unused_folder() -> PathBuf {
    let name = format!("rasp-{:08x}", random() >> 32_u32);
    let usual = std::env::temp_dir();
    let short = Path::new("/tmp").join(&name);
    if cfg!(unix)
        && usual.as_os_str().len() > LONGEST_TEMPORARY
        && private_folder(&short).is_ok()
        && std::fs::remove_dir(&short).is_ok()
    {
        return short;
    }
    usual.join(name)
}

#[cfg(unix)]
pub(crate) fn private_folder(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(unix))]
pub(crate) fn private_folder(path: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().create(path)
}

const LONGEST_TEMPORARY: usize = 40;

const TIDY_WITHIN: Duration = Duration::from_secs(5);

fn let_them_tidy(companions: &[(u32, &Path)], hurry: impl Fn() -> bool) {
    let mut left: Vec<(sysinfo::Pid, &Path, usize)> = companions
        .iter()
        .map(|(id, folder)| (sysinfo::Pid::from_u32(*id), *folder, 0))
        .collect();
    let mut system = sysinfo::System::new();
    let started = Instant::now();
    while started.elapsed() < TIDY_WITHIN && !hurry() {
        let pids: Vec<sysinfo::Pid> = left.iter().map(|(pid, ..)| *pid).collect();
        _ = system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&pids),
            true,
            sysinfo::ProcessRefreshKind::nothing().without_tasks(),
        );
        left.retain_mut(|(pid, folder, gone)| {
            *gone = if folder.exists() { 0 } else { *gone + 1 };
            *gone < GONE_FOR
                && system
                    .process(*pid)
                    .is_some_and(|process| process.status() != sysinfo::ProcessStatus::Zombie)
        });
        if left.is_empty() {
            break;
        }
        thread::sleep(CLEAR_EVERY);
    }
}

const CLEAR_WITHIN: Duration = Duration::from_secs(10);

const CLEAR_EVERY: Duration = Duration::from_millis(25);

const GONE_FOR: usize = 4;

const LONGEST_END: Duration = Duration::from_secs(20);

const NAMED_WITHIN: Duration = Duration::from_secs(2);

fn clear(folders: &[&Path]) {
    static OUTLIVED: AtomicBool = AtomicBool::new(false);
    let started = Instant::now();
    let mut left: Vec<(&Path, usize)> = folders.iter().map(|folder| (*folder, 0)).collect();
    while !left.is_empty() && started.elapsed() < CLEAR_WITHIN {
        if started.elapsed() >= NAMED_WITHIN {
            OUTLIVED.store(true, Ordering::Release);
        }
        let ready = left.iter().any(|(_, gone)| gone + 1 == GONE_FOR);
        let words = if ready && !OUTLIVED.load(Ordering::Acquire) {
            words_of_processes()
        } else {
            Vec::new()
        };
        left.retain_mut(|(folder, gone)| {
            let named = *gone + 1 == GONE_FOR && is_named(folder, &words);
            let removed = std::fs::remove_dir_all(*folder);
            let missing = removed.is_err_and(|error| error.kind() == ErrorKind::NotFound);
            *gone = if missing && !folder.exists() && !named {
                *gone + 1
            } else {
                0
            };
            *gone < GONE_FOR
        });
        if !left.is_empty() {
            thread::sleep(CLEAR_EVERY);
        }
    }
}

fn is_named(folder: &Path, words: &[String]) -> bool {
    let name = folder.file_name().map(std::ffi::OsStr::to_string_lossy);
    name.is_some_and(|name| words.iter().any(|word| word.contains(&*name)))
}

fn words_of_processes() -> Vec<String> {
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cmd(sysinfo::UpdateKind::Always),
    );
    system
        .processes()
        .values()
        .filter(|process| process.status() != sysinfo::ProcessStatus::Zombie)
        .flat_map(sysinfo::Process::cmd)
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

#[derive(Debug)]
pub(crate) struct Companion {
    tree: ProcessTree,
    scratch: PathBuf,
    requests: Option<ChildStdin>,
}

impl Companion {
    pub(crate) fn start(
        command: impl FnOnce(&Path) -> std::io::Result<Command>,
    ) -> std::io::Result<Self> {
        watch_signals();
        let starting = STARTING.pass();
        let mut companions = COMPANIONS.lock().unwrap_or_else(PoisonError::into_inner);
        if rasp_ends() {
            drop((companions, starting));
            crate::crash::stay_here();
        }
        let scratch = unused_folder();
        let mut command = command(&scratch)?;
        let tree = crate::tools::managed::spawn(
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )
        .inspect_err(|_| drop(std::fs::remove_dir_all(&scratch)))?;
        #[cfg(windows)]
        tree.outlive_rasp();
        drop(companions.insert(tree.id(), scratch.clone()));
        drop((companions, starting));
        Ok(Self {
            tree,
            scratch,
            requests: None,
        })
    }

    pub(crate) fn pipes(&mut self) -> Option<(ChildStdout, ChildStderr)> {
        self.requests = self.tree.take_stdin();
        self.tree.take_stdout().zip(self.tree.take_stderr())
    }

    pub(crate) fn ask(&mut self, request: &[u8]) -> std::io::Result<()> {
        let requests = self.requests.as_mut().ok_or(ErrorKind::BrokenPipe)?;
        let asking = || {
            hold_broken_pipes();
            requests.write_all(request)?;
            requests.flush()
        };
        thread::scope(|scope| scope.spawn(asking).join())
            .unwrap_or_else(|_| Err(ErrorKind::BrokenPipe.into()))
    }

    pub(crate) fn end(&mut self) {
        let mut companions = COMPANIONS.lock().unwrap_or_else(PoisonError::into_inner);
        if companions.contains_key(&self.tree.id()) && !rasp_ends() {
            drop(self.requests.take());
            #[cfg(unix)]
            ask_to_end(self.tree.id());
            let_them_tidy(&[(self.tree.id(), &self.scratch)], rasp_ends);
            if !rasp_ends() {
                self.tree.kill();
                clear(&[&self.scratch]);
                drop(companions.remove(&self.tree.id()));
            }
        }
        drop(companions);
        stop_if_rasp_ends();
    }
}

impl Drop for Companion {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(windows)]
fn kill_families(leaders: &BTreeSet<u32>) {
    leaders.iter().copied().for_each(kill_group);
}

#[cfg(unix)]
fn kill_families(leaders: &BTreeSet<u32>) {
    use nix::sys::signal::Signal::{SIGKILL, SIGSTOP};

    let mut found: Vec<_> = leaders
        .iter()
        .copied()
        .map(sysinfo::Pid::from_u32)
        .collect();
    let mut stopped = 0;
    while stopped < found.len() {
        for member in found.iter().skip(stopped) {
            signal(member.as_u32(), SIGSTOP);
        }
        stopped = found.len();
        let mut system = sysinfo::System::new();
        _ = system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing().without_tasks(),
        );
        found = family(&system, found);
    }
    for member in found {
        signal(member.as_u32(), SIGKILL);
    }
}

#[cfg(windows)]
fn kill_group(id: u32) {
    drop(
        Command::new("taskkill")
            .args(["/T", "/F", "/PID", &id.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status(),
    );
}

fn held_within<T>(mutex: &Mutex<T>, patience: Duration) -> Option<MutexGuard<'_, T>> {
    let asked = Instant::now();
    loop {
        match mutex.try_lock() {
            Ok(held) => return Some(held),
            Err(TryLockError::Poisoned(held)) => return Some(held.into_inner()),
            Err(TryLockError::WouldBlock) if asked.elapsed() >= patience => return None,
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(1)),
        }
    }
}

pub(crate) fn end_all(nothing_starts: bool) {
    end_the_running();
    if !nothing_starts {
        wait_for_the_starting();
    }
    if let Ok(running) = UNLIMITED.lock() {
        kill_families(&running);
    }
    end_the_companions();
    #[cfg(target_os = "linux")]
    if let Some(scratch) = held_within(&SCRATCH, LONGEST_END) {
        clear(&scratch.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    }
}

fn end_the_companions() {
    let Some(mut companions) = held_within(&COMPANIONS, LONGEST_END) else {
        return;
    };
    #[cfg(unix)]
    {
        companions.keys().copied().for_each(ask_to_end);
        let all: Vec<(u32, &Path)> = companions
            .iter()
            .map(|(id, folder)| (*id, folder.as_path()))
            .collect();
        let_them_tidy(&all, || false);
    }
    companions.keys().copied().for_each(kill_group);
    clear(
        &companions
            .values()
            .map(PathBuf::as_path)
            .collect::<Vec<_>>(),
    );
    companions.clear();
}

#[cfg(not(unix))]
pub(crate) const fn watch_signals() {}

#[cfg(not(unix))]
pub(crate) const fn note_signals_in(_: &Path) -> bool {
    true
}

#[cfg(not(unix))]
pub(crate) const fn interrupted() -> bool {
    false
}

#[cfg(not(unix))]
pub(crate) const fn end_by_noted_signal(_: &Path) {}

#[cfg(not(unix))]
pub(crate) const fn hold_signals() {}

#[cfg(not(unix))]
pub(crate) const fn hold_broken_pipes() {}

#[cfg(not(unix))]
pub(crate) const fn let_signals_through() {}

#[cfg(unix)]
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
const ENDING_SIGNALS: [i32; 4] = [
    signal_hook::consts::SIGINT,
    signal_hook::consts::SIGTERM,
    signal_hook::consts::SIGHUP,
    signal_hook::consts::SIGQUIT,
];

#[cfg(unix)]
fn ending() -> &'static [i32] {
    static HEEDED: std::sync::LazyLock<Vec<i32>> = std::sync::LazyLock::new(heeded);
    &HEEDED
}

#[cfg(target_os = "macos")]
fn heeded() -> Vec<i32> {
    heeded_when_raised().unwrap_or_else(|| ENDING_SIGNALS.to_vec())
}

#[cfg(target_os = "macos")]
fn heeded_when_raised() -> Option<Vec<i32>> {
    use nix::sys::pthread::{pthread_kill, pthread_self};
    use nix::sys::signal::{SigmaskHow, Signal};
    let last = Signal::SIGWINCH;
    let seen = std::sync::Arc::new(AtomicBool::new(false));
    _ = signal_hook::flag::register(last as i32, seen).ok()?;
    let mut raised = signals();
    raised.add(last);
    let before = raised.thread_swap_mask(SigmaskHow::SIG_BLOCK).ok()?;
    let mut heeded = Vec::new();
    let sent = raised
        .iter()
        .all(|signal| pthread_kill(pthread_self(), signal).is_ok());
    while sent && let Ok(signal) = raised.wait() {
        if signal == last {
            break;
        }
        heeded.push(signal as i32);
    }
    before.thread_set_mask().ok()?;
    sent.then_some(heeded)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn heeded() -> Vec<i32> {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    ENDING_SIGNALS
        .into_iter()
        .filter(|signal| !ignores(&status, *signal))
        .collect()
}

#[cfg(unix)]
fn signals() -> nix::sys::signal::SigSet {
    ENDING_SIGNALS
        .iter()
        .filter_map(|signal| nix::sys::signal::Signal::try_from(*signal).ok())
        .collect()
}

#[cfg(unix)]
pub(crate) fn hold_signals() {
    _ = signals().thread_block();
}

#[cfg(unix)]
pub(crate) fn hold_broken_pipes() {
    let broken = nix::sys::signal::SigSet::from(nix::sys::signal::Signal::SIGPIPE);
    _ = broken.thread_block();
}

#[cfg(unix)]
pub(crate) fn let_signals_through() {
    _ = signals().thread_unblock();
}

#[cfg(all(unix, any(test, not(target_os = "macos"))))]
fn ignores(status: &str, signal: i32) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_some_and(|mask| mask >> (signal - 1) & 1 == 1)
}

#[cfg(unix)]
pub(crate) fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

#[cfg(unix)]
pub(crate) fn note_signals_in(folder: &Path) -> bool {
    ending().iter().all(|signal| {
        std::fs::File::create(folder.join(signal.to_string()))
            .and_then(|note| signal_hook::low_level::pipe::register(*signal, note))
            .is_ok()
    })
}

#[cfg(unix)]
pub(crate) fn end_by_noted_signal(folder: &Path) {
    let noted = ENDING_SIGNALS.iter().find(|signal| {
        std::fs::metadata(folder.join(signal.to_string())).is_ok_and(|note| note.len() > 0)
    });
    let noted = noted.copied();
    for signal in ENDING_SIGNALS {
        drop(std::fs::remove_file(folder.join(signal.to_string())));
    }
    if let Some(signal) = noted {
        crate::crash::remove_state(folder);
        end_by(signal);
    }
}

#[cfg(unix)]
fn end_by(signal: i32) {
    if std::process::id() == 1 {
        signal_hook::low_level::exit(128 + signal);
    }
    drop(signal_hook::low_level::emulate_default_handler(signal));
}

#[cfg(unix)]
pub(crate) fn watch_signals() {
    static WATCHING: std::sync::Once = std::sync::Once::new();
    static ALONE: AtomicBool = AtomicBool::new(true);
    WATCHING.call_once(|| {
        use signal_hook::flag;
        let Ok(mut signals) = signal_hook::iterator::Signals::new(ending()) else {
            return;
        };
        for signal in ending().iter().copied() {
            drop(flag::register(signal, &INTERRUPTED));
        }
        let watching = thread::Builder::new()
            .name("rasp-signals".to_owned())
            .spawn(move || {
                if let Some(signal) = signals.forever().next() {
                    INTERRUPTED.store(true, Ordering::SeqCst);
                    let idle = STARTING.close(LONGEST_START_AT_AN_END);
                    end_all(idle.is_some());
                    let _written = rasp_write::wait_and_block();
                    end_by(signal);
                    drop(idle);
                }
            });
        if watching.is_err() {
            for signal in ending().iter().copied() {
                drop(flag::register_conditional_default(signal, &ALONE));
            }
        }
    });
}

#[cfg(test)]
mod ending_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_starts_once_the_gate_is_closed() {
        let gate = super::Gate(std::sync::RwLock::new(()));
        let passed = std::sync::atomic::AtomicBool::new(false);
        let came = std::sync::atomic::AtomicBool::new(false);
        let starting = gate.pass();
        assert!(gate.close(Duration::from_millis(5)).is_none());
        drop(starting);
        std::thread::scope(|scope| {
            let closed = gate.close(Duration::from_secs(5));
            assert!(closed.is_some());
            let _waiting = scope.spawn(|| {
                came.store(true, std::sync::atomic::Ordering::SeqCst);
                let _starting = gate.pass();
                passed.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            while !came.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(50));
            assert!(!passed.load(std::sync::atomic::Ordering::SeqCst));
            drop(closed);
        });
        assert!(passed.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn a_nested_rasp_forgets_the_restart_of_this_one() {
        let command = super::rasp().unwrap();
        for name in ["RASP_CRASH_RESTARTED", "RASP_CRASH_STATE"] {
            assert!(
                command
                    .get_envs()
                    .any(|(key, value)| key == name && value.is_none())
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn reads_which_signals_are_ignored() {
        let status = "Name:\trasp\nSigBlk:\t0000000000000000\nSigIgn:\t0000000000001003\n";
        assert!(super::ignores(status, 1));
        assert!(super::ignores(status, 2));
        assert!(!super::ignores(status, 15));
        assert!(!super::ignores("", 1));
    }

    use std::collections::BTreeMap;
    use std::time::Duration;

    use super::{LEAST_JAVA, MIB, fits, half_available, pause};

    #[test]
    fn a_quick_child_is_noticed_as_soon_as_it_ends() {
        let ends_after = |run: Duration| {
            let mut at = Duration::ZERO;
            while at < run {
                at += pause(at);
            }
            at.saturating_sub(run)
        };
        assert!(ends_after(Duration::from_millis(4)) < Duration::from_millis(1));
        assert!(ends_after(Duration::from_millis(12)) < Duration::from_millis(2));
        assert_eq!(pause(Duration::from_secs(5)), Duration::from_millis(10));
    }

    #[test]
    fn a_child_starts_only_while_the_running_ones_and_it_fit_the_budget() {
        let mut peaks = BTreeMap::new();
        let budget = Some(2048 * MIB);
        assert!(fits(&[], &peaks, "clang-tidy", 0, Some(MIB)));
        assert!(fits(
            &[("clang-tidy", 50 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            budget
        ));
        assert!(fits(
            &[("clang-tidy", 50 * MIB), ("clang-tidy", 50 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            budget
        ));
        assert!(!fits(
            &[
                ("clang-tidy", 50 * MIB),
                ("clang-tidy", 50 * MIB),
                ("clang-tidy", 50 * MIB)
            ],
            &peaks,
            "clang-tidy",
            0,
            budget
        ));
        assert!(!fits(
            &[("clang-tidy", 1200 * MIB), ("clang-tidy", 300 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            budget
        ));
        _ = peaks.insert("clang-tidy".to_owned(), 1500 * MIB);
        assert!(!fits(
            &[("clang-tidy", 100 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            budget
        ));
        assert!(fits(&[("shfmt", 10 * MIB)], &peaks, "shfmt", 0, budget));
        assert!(fits(
            &[("clang-tidy", 4096 * MIB), ("clang-tidy", 4096 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            None
        ));
    }

    #[test]
    fn a_container_limit_below_the_machine_sets_the_budget() {
        assert_eq!(half_available(32768 * MIB, None), 16384 * MIB);
        assert_eq!(half_available(32768 * MIB, Some(2048 * MIB)), 1024 * MIB);
        assert_eq!(half_available(32768 * MIB, Some(u64::MAX)), 16384 * MIB);
    }

    #[test]
    fn a_child_that_gave_way_waits_for_the_memory_it_had_reached() {
        let peaks = BTreeMap::new();
        let budget = Some(4096 * MIB);
        let live = [("clang-format", 2048 * MIB)];
        assert!(fits(&live, &peaks, "clang-format", 0, budget));
        assert!(!fits(&live, &peaks, "clang-format", 2100 * MIB, budget));
        assert!(fits(&[], &peaks, "clang-format", 9000 * MIB, budget));
    }

    #[test]
    fn java_processes_started_together_reserve_what_one_grows_to() {
        let peaks = BTreeMap::from([("java".to_owned(), 40 * MIB)]);
        let budget = Some(3 * LEAST_JAVA);
        let running = [("java", 0), ("java", 40 * MIB), ("java", 0)];
        assert!(fits(&running[..2], &peaks, "java", 0, budget));
        assert!(!fits(&running, &peaks, "java", 0, budget));
        assert!(fits(&[], &peaks, "java", 0, Some(MIB)));
    }
}
