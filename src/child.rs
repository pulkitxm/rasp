use rasp_cfamily::budget::Spent;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{
    ChildStderr, ChildStdin, ChildStdout, Command, ExitCode, ExitStatus, Output, Stdio,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{
    Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, RwLockReadGuard,
    RwLockWriteGuard, TryLockError,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::confined::Confined;
mod heavy;
mod listen;
#[cfg(unix)]
mod still;
pub(crate) use heavy::patience;
#[cfg(unix)]
pub(crate) use still::{STARTED_BY, expect_tasks, let_the_attendant_go, look_after_tasks};

use crate::process_tree::{ProcessTree, runs};
#[cfg(unix)]
use crate::process_tree::{ask_to_end, is_a_child, kill_group, kill_own_group, signal};

#[cfg(feature = "sql")]
mod served;
#[cfg(feature = "sql")]
pub(crate) use served::{Question, Served};

pub(crate) const SPAWNED: &str = "RASP_SPAWNED_BY_RASP";

pub(crate) fn rasp() -> std::io::Result<Command> {
    let exe = std::env::current_exe()?;
    let replaced = cfg!(target_os = "linux") && !exe.exists();
    let mut command = Command::new(if replaced {
        PathBuf::from("/proc/self/exe")
    } else {
        exe
    });
    _ = command.env(SPAWNED, "1");
    crate::crash::forget_restarts(&mut command);
    Ok(command)
}

#[cfg(feature = "sql")]
pub(crate) fn rasp_for_all_threads() -> std::io::Result<Command> {
    let program = if cfg!(target_os = "linux") {
        PathBuf::from("/proc/self/exe")
    } else {
        std::env::current_exe()?
    };
    let mut command = Command::new(program);
    _ = command.env_remove(SPAWNED);
    Ok(command)
}

struct Entry(RwLock<()>);

static STARTING: Entry = Entry(RwLock::new(()));

const LONGEST_START: Duration = Duration::from_secs(5);
#[cfg(unix)]
const LONGEST_START_AT_AN_END: Duration = Duration::from_secs(1);

impl Entry {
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

pub(crate) const OWN_SESSION: &str = "RASP_OWN_SESSION";

#[cfg(unix)]
pub(crate) fn enter_own_session() -> Option<ExitCode> {
    use std::os::unix::process::CommandExt as _;
    drop(std::env::var_os(OWN_SESSION)?);
    let mut args = std::env::args_os().skip(1);
    let program = args.next()?;
    _ = nix::unistd::setsid();
    let error = Command::new(&program)
        .args(args)
        .env_remove(OWN_SESSION)
        .exec();
    drop(writeln!(
        std::io::stderr(),
        "rasp: cannot start {}: {error}",
        program.display()
    ));
    Some(ExitCode::from(127))
}

#[cfg(windows)]
#[expect(
    clippy::exit,
    reason = "an ExitCode holds one byte, and a crash on Windows has a longer code"
)]
pub(crate) fn enter_own_session() -> Option<ExitCode> {
    drop(std::env::var_os(OWN_SESSION)?);
    let mut args = std::env::args_os().skip(1);
    let program = args.next()?;
    let mut command = Command::new(&program);
    _ = command.args(args).env_remove(OWN_SESSION);
    match ProcessTree::spawn(&mut command).and_then(ProcessTree::hold) {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => drop(writeln!(
            std::io::stderr(),
            "rasp: cannot start {}: {error}",
            program.display()
        )),
    }
    Some(ExitCode::from(127))
}

const RESERVE_NOTHING: [(&str, &str); 3] = [
    ("RASP_RESERVES_NOTHING", "1"),
    ("MALLOC_ARENA_MAX", "1"),
    ("MIMALLOC_ARENA_RESERVE", "0"),
];

fn reserves_nothing() -> bool {
    std::env::var_os(RESERVE_NOTHING[0].0).is_some()
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn reserve_no_space() {
    use std::os::unix::process::CommandExt as _;
    if !rasp_write::is_short_of_space() || reserves_nothing() {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut args = std::env::args_os();
    let mut command = Command::new(program);
    if let Some(name) = args.next() {
        _ = command.arg0(name);
    }
    drop(command.args(args).envs(RESERVE_NOTHING).exec());
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) const fn reserve_no_space() {}

pub(crate) fn let_it_reserve_space(command: &mut Command) {
    if reserves_nothing() {
        for (name, _) in RESERVE_NOTHING {
            _ = command.env_remove(name);
        }
    }
}

pub(crate) struct Session {
    tree: ProcessTree,
    is_own: bool,
}

#[cfg(unix)]
static SESSIONS: Mutex<BTreeMap<u32, Duration>> = Mutex::new(BTreeMap::new());

#[cfg(unix)]
const TIME_TO_END: Duration = Duration::from_secs(3);

#[cfg(unix)]
const TIME_TO_END_INSIDE: Duration = Duration::from_secs(1);

impl Session {
    #[cfg(unix)]
    pub(crate) fn start(command: &mut Command, is_own: bool) -> std::io::Result<Self> {
        let _starting = STARTING.pass();
        let mut sessions = SESSIONS.lock().unwrap_or_else(PoisonError::into_inner);
        let tree = ProcessTree::foreground(command)?;
        if is_own {
            _ = sessions.insert(tree.id(), time_to_end());
            still::attend_after(Duration::ZERO);
        }
        drop(sessions);
        Ok(Self { tree, is_own })
    }

    #[cfg(windows)]
    pub(crate) fn start(command: &mut Command, is_own: bool) -> std::io::Result<Self> {
        let tree = ProcessTree::spawn(command)?;
        Ok(Self { tree, is_own })
    }

    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.tree.try_wait()
    }

    pub(crate) fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.tree.wait()
    }

    #[cfg(unix)]
    pub(crate) fn end(self) -> bool {
        if !self.is_own {
            return false;
        }
        let id = self.tree.id();
        let was_running = end_sessions(&[id], time_to_end());
        _ = SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        stop_if_rasp_ends();
        was_running
    }

    #[cfg(unix)]
    pub(crate) fn leave(self) {
        _ = SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.tree.id());
        stop_if_rasp_ends();
    }

    #[cfg(windows)]
    pub(crate) fn leave(self) {
        drop(self);
    }

    #[cfg(windows)]
    pub(crate) fn end(mut self) -> bool {
        if self.is_own {
            self.tree.kill();
        }
        false
    }
}

#[cfg(unix)]
fn time_to_end() -> Duration {
    if crate::pipeline::is_inside_a_run() {
        TIME_TO_END_INSIDE
    } else {
        TIME_TO_END
    }
}

#[cfg(unix)]
fn end_sessions(sessions: &[u32], time: Duration) -> bool {
    use nix::sys::signal::Signal::{SIGCONT, SIGKILL, SIGSTOP, SIGTERM};
    if sessions.is_empty() {
        return false;
    }
    let is_in = |pid| {
        nix::unistd::getsid(Some(pid)).is_ok_and(|session| {
            u32::try_from(session.as_raw()).is_ok_and(|session| sessions.contains(&session))
        })
    };
    let mut members = living(is_in);
    if members.is_empty() {
        return false;
    }
    for signal in [SIGSTOP, SIGTERM, SIGCONT] {
        signal_all(&members, is_in, signal);
    }
    let asked = Instant::now();
    while asked.elapsed() < time {
        thread::sleep(Duration::from_millis(20));
        members = living(is_in);
        if members.is_empty() {
            return true;
        }
    }
    signal_all(&members, is_in, SIGKILL);
    true
}

#[cfg(unix)]
fn signal_all(
    members: &[nix::unistd::Pid],
    is_ours: impl Fn(nix::unistd::Pid) -> bool,
    signal: nix::sys::signal::Signal,
) {
    for member in members {
        #[cfg(target_os = "linux")]
        if let Some(held) = held(*member)
            && is_ours(*member)
            && send(&held, signal)
        {
            continue;
        }
        if is_ours(*member) {
            _ = nix::sys::signal::kill(*member, signal);
        }
    }
}

#[cfg(target_os = "linux")]
fn held(pid: nix::unistd::Pid) -> Option<std::os::fd::OwnedFd> {
    let pid = rustix::process::Pid::from_raw(pid.as_raw())?;
    rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).ok()
}

#[cfg(target_os = "linux")]
fn send(held: &std::os::fd::OwnedFd, signal: nix::sys::signal::Signal) -> bool {
    rustix::process::Signal::from_named_raw(signal as i32)
        .is_some_and(|signal| rustix::process::pidfd_send_signal(held, signal).is_ok())
}

#[cfg(unix)]
fn living(is_ours: impl Fn(nix::unistd::Pid) -> bool) -> Vec<nix::unistd::Pid> {
    use sysinfo::{ProcessRefreshKind, ProcessStatus, ProcessesToUpdate};
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    system
        .processes()
        .iter()
        .filter(|(pid, found)| {
            !matches!(found.status(), ProcessStatus::Zombie | ProcessStatus::Dead)
                || other_threads_live(pid.as_u32())
        })
        .filter_map(|(pid, _)| i32::try_from(pid.as_u32()).ok())
        .map(nix::unistd::Pid::from_raw)
        .filter(|pid| is_ours(*pid))
        .collect()
}

#[cfg(target_os = "linux")]
fn other_threads_live(pid: u32) -> bool {
    std::fs::read_dir(format!("/proc/{pid}/task")).is_ok_and(|threads| threads.count() > 1)
}

#[cfg(all(unix, not(target_os = "linux")))]
const fn other_threads_live(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
fn nothing_lives(is_ours: impl Fn(nix::unistd::Pid) -> bool) -> bool {
    #[cfg(target_os = "linux")]
    if !proc_shows_own_numbers() {
        return false;
    }
    let own = nix::unistd::getpid();
    living(|pid| pid == own || is_ours(pid)) == [own]
}

#[cfg(target_os = "linux")]
pub(crate) fn wait_until_nothing_lives_in_the_group(leader: u32) {
    let is_in =
        |pid: nix::unistd::Pid| u32::try_from(pid.as_raw()).is_ok_and(|pid| in_group(pid, leader));
    let killed = Instant::now();
    while proc_shows_own_numbers() && !living(is_in).is_empty() && killed.elapsed() < TIME_TO_END {
        thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(windows)]
pub(crate) const fn in_own_session(_command: &Command) -> Option<Command> {
    None
}

#[cfg(unix)]
pub(crate) fn in_own_session(command: &Command) -> Option<Command> {
    let rasp = std::env::current_exe().ok().filter(|path| path.is_file())?;
    watch_signals();
    let mut own = Command::new(rasp);
    _ = own.arg(command.get_program()).args(command.get_args());
    if let Some(dir) = command.get_current_dir() {
        _ = own.current_dir(dir);
    }
    for (name, value) in command.get_envs() {
        _ = match value {
            Some(value) => own.env(name, value),
            None => own.env_remove(name),
        };
    }
    _ = own.env(OWN_SESSION, "1");
    Some(own)
}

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

pub(crate) fn beside<T: Send + 'static>(
    child: &mut ProcessTree,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<JoinHandle<T>> {
    thread::Builder::new().spawn(work).map_err(|error| {
        child.kill();
        cannot_talk(&error)
    })
}

fn cannot_talk(error: &std::io::Error) -> std::io::Error {
    std::io::Error::other(format!(
        "cannot start a thread to exchange data with a program: {error}"
    ))
}

fn drain<R: Read + Send + 'static>(
    child: &mut ProcessTree,
    pipe: Option<R>,
) -> std::io::Result<Drained> {
    beside(child, move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut bytes));
        }
        bytes
    })
}

type Drained = JoinHandle<Vec<u8>>;

fn drain_both(child: &mut ProcessTree) -> std::io::Result<(Drained, Drained)> {
    let (stdout, stderr) = (child.take_stdout(), child.take_stderr());
    Ok((drain(child, stdout)?, drain(child, stderr)?))
}

fn drain_timed<R: Read + Send + 'static>(
    child: &mut ProcessTree,
    pipe: Option<R>,
    heard: Arc<Mutex<Instant>>,
) -> std::io::Result<Drained> {
    beside(child, move || {
        let mut bytes = Vec::new();
        let mut buffer = vec![0; 1 << 16];
        let Some(mut pipe) = pipe else {
            return bytes;
        };
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) => return bytes,
                Ok(read) => {
                    bytes.extend(buffer.iter().take(read));
                    *heard.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return bytes,
            }
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) time: Option<Duration>,
    pub(crate) memory: Option<u64>,
    since_output: bool,
    leaves_nothing: bool,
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
static BUILDING: Mutex<Option<u32>> = Mutex::new(None);

static ENDING: AtomicBool = AtomicBool::new(false);

pub(crate) fn rasp_ends() -> bool {
    ENDING.load(Ordering::SeqCst)
}

static COMPANIONS: Mutex<BTreeMap<u32, PathBuf>> = Mutex::new(BTreeMap::new());

static WHOLE_PROJECT: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

static LEFTOVERS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

static STOPS_WHOLE_PROJECTS: OnceLock<()> = OnceLock::new();

static PEAKS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

static SLOTS: AtomicU64 = AtomicU64::new(0);

static IN_PROCESS: Gate = Gate::new();

struct Gate {
    held: Mutex<u64>,
    released: Condvar,
}

impl Gate {
    const fn new() -> Self {
        Self {
            held: Mutex::new(0),
            released: Condvar::new(),
        }
    }

    fn held(&self) -> u64 {
        *self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold(&self, bytes: u64, budget: Option<u64>, others: impl Fn() -> u64) -> Held<'_> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        while *held > 0
            && budget
                .is_some_and(|budget| held.saturating_add(bytes).saturating_add(others()) > budget)
        {
            held = self
                .released
                .wait_timeout(held, ADMIT_EVERY)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *held = held.saturating_add(bytes);
        drop(held);
        Held { gate: self, bytes }
    }
}

pub(crate) struct Held<'a> {
    gate: &'a Gate,
    bytes: u64,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut held = self
            .gate
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *held = held.saturating_sub(self.bytes);
        drop(held);
        self.gate.released.notify_all();
    }
}

pub(crate) fn hold_memory(bytes: u64) -> Held<'static> {
    IN_PROCESS.hold(bytes, budget(), children_memory)
}

#[cfg(test)]
pub(crate) fn held_memory() -> u64 {
    IN_PROCESS.held()
}

fn children_memory() -> u64 {
    RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .map(|running| running.rss.max(LEAST))
        .fold(0, u64::saturating_add)
}

const MIB: u64 = 1024 * 1024;

const LEAST: u64 = 600 * MIB;

const LEAST_JAVA: u64 = 2300 * MIB;

const GRACE: Duration = Duration::from_secs(2);
#[cfg(unix)]
const GRACE_FOR_TASKS: Duration = Duration::from_secs(5);

const STOPPED_WITHIN: Duration = Duration::from_secs(1);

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
    let child = ProcessTree::foreground(
        command
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    drop(starting);
    read(child, cancelled)
}

pub(crate) fn run_in_own_session_unless(
    command: Command,
    cancelled: &AtomicBool,
) -> std::io::Result<Option<Finished>> {
    let own = in_own_session(&command);
    let is_own = own.is_some();
    let mut command = own.unwrap_or(command);
    let Session { tree, .. } = Session::start(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
        is_own,
    )?;
    #[cfg(unix)]
    let id = tree.id();
    #[cfg(unix)]
    if is_own {
        _ = SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, GRACE_FOR_TASKS);
    }
    let finished = read(tree, cancelled);
    #[cfg(unix)]
    {
        _ = SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
    }
    finished
}

struct Building;

impl Drop for Building {
    fn drop(&mut self) {
        *BUILDING.lock().unwrap_or_else(PoisonError::into_inner) = None;
        stop_if_rasp_ends();
    }
}

pub(crate) fn run_build(command: &mut Command, stdin: Stdio) -> std::io::Result<Finished> {
    let starting = STARTING.pass();
    let mut building = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut child = ProcessTree::spawn(
        command
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    *building = Some(child.id());
    drop((building, starting));
    let _building = Building;
    let (stdout, stderr) = (child.take_stdout(), child.take_stderr());
    let stdout = Heard::listen(&mut child, stdout)?;
    let stderr = Heard::listen(&mut child, stderr)?;
    let status = loop {
        if let Some(status) = child.try_wait_unless_asked()? {
            break status;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let ended = Instant::now();
    Ok(Finished {
        status,
        stdout: stdout.until(ended),
        stderr: stderr.until(ended),
    })
}

struct Heard {
    bytes: Arc<Mutex<Vec<u8>>>,
    listener: JoinHandle<()>,
}

impl Heard {
    fn listen<R: Read + Send + 'static>(
        child: &mut ProcessTree,
        mut pipe: Option<R>,
    ) -> std::io::Result<Self> {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&bytes);
        let listener = beside(child, move || {
            let mut part = [0; 8192];
            while let Some(pipe) = &mut pipe {
                match pipe.read(&mut part) {
                    Ok(0) => break,
                    Ok(count) => heard
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend(part.iter().take(count)),
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        })?;
        Ok(Self { bytes, listener })
    }

    fn until(self, ended: Instant) -> Vec<u8> {
        while !self.listener.is_finished() && ended.elapsed() < GRACE {
            thread::sleep(pause(ended.elapsed()));
        }
        if self.listener.is_finished() {
            drop(self.listener.join());
        }
        std::mem::take(&mut self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn read(mut child: ProcessTree, cancelled: &AtomicBool) -> std::io::Result<Option<Finished>> {
    let (stdout, stderr) = drain_both(&mut child)?;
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

#[cfg_attr(
    not(unix),
    expect(clippy::unnecessary_wraps, reason = "it can fail on Unix")
)]
pub(crate) fn end(child: &mut ProcessTree) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()).map(nix::unistd::Pid::from_raw)
        && child.try_wait().is_ok()
    {
        use nix::sys::signal::{Signal, kill, killpg};
        let is_in = |member| nix::unistd::getpgid(Some(member)) == Ok(pid);
        let leads_a_group = is_in(pid);
        let patience = if !leads_a_group {
            _ = kill(pid, Signal::SIGTERM);
            GRACE
        } else if killpg(pid, Signal::SIGTERM).is_ok() {
            GRACE_FOR_TASKS
        } else {
            Duration::ZERO
        };
        let asked = Instant::now();
        while asked.elapsed() < patience {
            let is_done = child.try_wait()?.is_some();
            if is_done && (!leads_a_group || nothing_lives(is_in)) {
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
            since_output: false,
            leaves_nothing: false,
        }
    }

    pub(crate) const fn leaves_nothing(self) -> Self {
        Self {
            leaves_nothing: true,
            ..self
        }
    }

    pub(crate) fn since_output() -> Self {
        Self {
            since_output: true,
            ..Self::per_file(1)
        }
    }

    pub(crate) fn memory_bytes(self) -> Option<u64> {
        self.memory.map(|mib| mib.saturating_mul(MIB))
    }

    pub(crate) fn per_batch(files: usize) -> Self {
        let (alone, all) = (Self::per_file(1), Self::per_file(files));
        let shared = alone
            .time
            .zip(all.time)
            .map(|(alone, all)| all.min(alone + all / 64));
        Self {
            time: shared,
            ..all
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
            stdout: Vec::new(),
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
            ..self
        }
    }

    pub(crate) fn timed_out(self, program: &Path) -> anyhow::Error {
        Stopped {
            tool: tool_name(program),
            reason: Reason::Time(self.time.unwrap_or_default()),
            stdout: Vec::new(),
        }
        .into()
    }

    pub(crate) fn overspent(self, program: &Path) -> anyhow::Error {
        Stopped {
            tool: tool_name(program),
            reason: Reason::Cpu(self.time.unwrap_or_default()),
            stdout: Vec::new(),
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
    stdout: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
enum Reason {
    Time(Duration),
    Cpu(Duration),
    Memory(u64),
    Depth,
}

impl Stopped {
    pub(crate) const fn is_too_deep(&self) -> bool {
        matches!(self.reason, Reason::Depth)
    }

    pub(crate) fn nested_too_deeply(tool: &str) -> anyhow::Error {
        Self {
            tool: tool.to_owned(),
            reason: Reason::Depth,
            stdout: Vec::new(),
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
            stdout: Vec::new(),
        })
    }

    pub(crate) fn after(tool: &str, limit: Duration) -> Self {
        Self {
            tool: tool.to_owned(),
            reason: Reason::Time(limit),
            stdout: Vec::new(),
        }
    }

    pub(crate) const fn ran_out_of_time(&self) -> bool {
        matches!(self.reason, Reason::Time(_) | Reason::Cpu(_))
    }

    pub(crate) fn of(self, tool: &str) -> Self {
        Self {
            tool: tool.to_owned(),
            ..self
        }
    }

    pub(crate) fn take_stdout(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.stdout)
    }
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.reason {
            Reason::Time(limit) => write!(f, "{} timed out after {}s", self.tool, limit.as_secs()),
            Reason::Cpu(limit) => write!(
                f,
                "{} used more than {}s of processor time",
                self.tool,
                limit.as_secs()
            ),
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
        let attempted = attempt(command, stdin, confined, limits, slot, &tool);
        let running = started.elapsed();
        let Attempted {
            ended,
            busy,
            stdout,
            stderr,
        } = match attempted {
            Ok(attempted) => attempted,
            Err(error) => return (Err(error.into()), running),
        };
        timer.tool(&tool, command);
        let (result, spent) = match ended {
            Ok(status) => {
                let output = Output {
                    status,
                    stdout,
                    stderr,
                };
                (Ok(output), busy)
            }
            Err(End::Crowded(rss)) => {
                needed = needed.max(rss);
                continue;
            }
            Err(End::Stopped(reason)) => {
                let spent = if matches!(reason, Reason::Time(_)) {
                    running
                } else {
                    busy
                };
                let stopped = Stopped {
                    tool,
                    reason,
                    stdout,
                };
                (Err(stopped.into()), spent)
            }
        };
        return (result, spent);
    }
}

pub(crate) fn stop_whole_projects_with_rasp() {
    _ = STOPS_WHOLE_PROJECTS.set(());
    watch_signals();
}

pub(crate) fn stops_whole_projects() -> bool {
    STOPS_WHOLE_PROJECTS.get().is_some()
}

pub(crate) struct Leftover(PathBuf);

impl Leftover {
    pub(crate) fn of_a_child(path: &Path) -> Self {
        watch_signals();
        #[cfg(windows)]
        clean_up_after_ctrl_c();
        _ = leftovers().insert(path.to_path_buf());
        Self(path.to_path_buf())
    }
}

impl Drop for Leftover {
    fn drop(&mut self) {
        let mut leftovers = leftovers();
        if leftovers.remove(&self.0) {
            remove(&self.0);
        }
    }
}

fn leftovers() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    LEFTOVERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn remove_leftovers() {
    let left = held_within(&LEFTOVERS, LONGEST_END).map(|left| left.clone());
    for path in &left.unwrap_or_default() {
        remove(path);
    }
}

fn remove(path: &Path) {
    let tries = if cfg!(windows) { 100 } else { 1 };
    for tried in 1..=tries {
        let removed = match std::fs::remove_file(path) {
            Err(_) if path.is_dir() => std::fs::remove_dir_all(path),
            removed => removed,
        };
        if tried == tries
            || removed.map_or_else(|error| error.kind() == ErrorKind::NotFound, |()| true)
        {
            return;
        }
        thread::sleep(ADMIT_EVERY / 2);
    }
}

#[cfg(windows)]
#[expect(
    clippy::exit,
    reason = "the handler runs on its own thread and ends the process as Ctrl+C would"
)]
pub(crate) fn clean_up_after_ctrl_c() {
    const STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A;
    static WATCHING: std::sync::Once = std::sync::Once::new();
    WATCHING.call_once(|| {
        drop(ctrlc::set_handler(|| {
            ENDING.store(true, Ordering::SeqCst);
            crate::write::end_trials(remove_leftovers, None);
            crate::crash::remove_temporary();
            std::process::exit(STATUS_CONTROL_C_EXIT.cast_signed());
        }));
    });
}

pub(crate) fn whole_project(command: &mut Command) -> std::io::Result<Output> {
    watch_signals();
    let command = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let largest = heavy::largest_ended();
    let mut child = rasp_write::once_a_program_can_start(|| {
        let starting = STARTING.pass();
        let mut running = WHOLE_PROJECT.lock().unwrap_or_else(PoisonError::into_inner);
        let child = crate::tools::managed::spawn_now(command)?;
        _ = running.insert(child.id());
        if rasp_ends() {
            stop_whole_projects(&BTreeSet::from([child.id()]));
        }
        drop((running, starting));
        #[cfg(unix)]
        still::attend_after(still::SHORT_RUN);
        Ok(child)
    })?;
    let output = drain_both(&mut child).and_then(|(stdout, stderr)| {
        let status = child.wait();
        let stdout = stdout.join().unwrap_or_default();
        let stderr = stderr.join().unwrap_or_default();
        Ok(Output {
            status: status?,
            stdout,
            stderr,
        })
    });
    let mut running = WHOLE_PROJECT.lock().unwrap_or_else(PoisonError::into_inner);
    _ = running.remove(&child.id());
    drop(running);
    stop_if_rasp_ends();
    let now = heavy::largest_ended();
    if now > largest {
        heavy::say_if_heavy(&tool_name(Path::new(command.get_program())), now);
    }
    output
}

fn stop_whole_projects(running: &BTreeSet<u32>) {
    running.iter().copied().for_each(kill_group);
    let asked = Instant::now();
    for id in running {
        while runs(*id) && asked.elapsed() < STOPPED_WITHIN {
            thread::sleep(Duration::from_millis(1));
        }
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
    let drained = drain_both(&mut child);
    let status = child.wait();
    _ = running().remove(&child.id());
    stop_if_rasp_ends();
    let (stdout, stderr) = drained?;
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
    let stderr = child.take_stderr();
    let stderr = drain(&mut child, stderr).inspect_err(|_| release(slot))?;
    let answered = AtomicBool::new(false);
    let (waited, talked) = thread::scope(|scope| {
        let work = || {
            hold_broken_pipes();
            let talked = pipes.map(|(input, output)| talk(input, BufReader::new(output)));
            answered.store(true, Ordering::Release);
            talked
        };
        let talking = match thread::Builder::new().spawn_scoped(scope, work) {
            Ok(talking) => talking,
            Err(error) => {
                child.kill();
                return (Err(cannot_talk(&error)), None);
            }
        };
        let waited = supervise(
            &mut child,
            limits,
            slot,
            &tool,
            Watch {
                answered: Some(&answered),
                heard: None,
                output: None,
            },
            &mut Busy::default(),
        );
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
        (_, Err(End::Stopped(reason))) => Err(Stopped {
            tool,
            reason,
            stdout: Vec::new(),
        }
        .into()),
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
    rasp_write::once_a_program_can_start(|| {
        start_now(command, confined, slot).inspect_err(|_| {
            if rasp_ends() {
                release(slot);
            }
        })
    })
    .inspect_err(|_| release(slot))
}

fn start_now(
    command: &mut Command,
    confined: Option<&Confined>,
    slot: u64,
) -> std::io::Result<ProcessTree> {
    let starting = STARTING.pass();
    let mut spawn = || crate::tools::managed::spawn_now(command);
    let child = match confined {
        Some(confined) => confined.run(spawn),
        None => spawn(),
    }?;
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
    drop(starting);
    Ok(child)
}

struct Exchange {
    writer: Option<JoinHandle<std::io::Result<()>>>,
    stdout: Drained,
    stderr: Drained,
}

impl Exchange {
    fn begin(
        child: &mut ProcessTree,
        stdin: Option<&str>,
        heard: Option<&Arc<Mutex<Instant>>>,
    ) -> std::io::Result<Self> {
        let (stdout, stderr) = (child.take_stdout(), child.take_stderr());
        let writer = match stdin.zip(child.take_stdin()) {
            Some((text, mut pipe)) => {
                let text = text.to_owned();
                Some(beside(child, move || {
                    hold_broken_pipes();
                    pipe.write_all(text.as_bytes())
                })?)
            }
            None => None,
        };
        let stdout = match heard {
            Some(heard) => drain_timed(child, stdout, Arc::clone(heard)),
            None => drain(child, stdout),
        }?;
        let stderr = drain(child, stderr)?;
        Ok(Self {
            writer,
            stdout,
            stderr,
        })
    }
}

fn attempt(
    command: &mut Command,
    stdin: Option<&str>,
    confined: Option<&Confined>,
    limits: Limits,
    slot: u64,
    tool: &str,
) -> std::io::Result<Attempted> {
    let mut child = start(command, confined, slot)?;
    let heard = limits
        .since_output
        .then(|| Arc::new(Mutex::new(Instant::now())));
    let Exchange {
        writer,
        stdout,
        stderr,
    } = Exchange::begin(&mut child, stdin, heard.as_ref()).inspect_err(|_| release(slot))?;
    let watch = Watch {
        answered: None,
        heard: heard.as_deref(),
        output: (!limits.leaves_nothing).then_some([&stdout, &stderr]),
    };
    let started = Instant::now();
    let mut spent = Busy::default();
    let waited = supervise(&mut child, limits, slot, tool, watch, &mut spent);
    let busy = spent.at_most_since(started);
    let is_stopped = !matches!(waited, Ok(Ok(_)));
    if limits.leaves_nothing || is_stopped {
        child.kill();
    }
    let stopped = is_stopped.then(Instant::now);
    if let Some(writer) = writer {
        drop(joined(writer, stopped));
    }
    let stdout = joined(stdout, stopped).unwrap_or_default();
    let stderr = joined(stderr, stopped).unwrap_or_default();
    release(slot);
    Ok(Attempted {
        ended: waited?,
        busy,
        stdout,
        stderr,
    })
}

fn joined<T>(helper: JoinHandle<T>, stopped: Option<Instant>) -> Option<T> {
    if let Some(stopped) = stopped {
        while !helper.is_finished() && stopped.elapsed() < GRACE {
            thread::sleep(pause_after_the_end(stopped));
        }
        if !helper.is_finished() {
            return None;
        }
    }
    helper.join().ok()
}

struct Attempted {
    ended: Result<ExitStatus, End>,
    busy: Duration,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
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

fn pause_after_the_end(ended: Instant) -> Duration {
    ended
        .elapsed()
        .clamp(Duration::from_micros(50), Duration::from_millis(10))
}

const STOOD_STILL: Duration = Duration::from_secs(1);

pub(crate) struct Waiting {
    since: Instant,
    went_on: Option<Instant>,
}

impl Waiting {
    pub(crate) fn new() -> Self {
        Self {
            since: Instant::now(),
            went_on: None,
        }
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.since.elapsed()
    }

    pub(crate) fn sleep(&mut self, pause: Duration) {
        let before = Instant::now();
        thread::sleep(pause);
        self.slept(before.elapsed().saturating_sub(pause));
    }

    fn slept(&mut self, too_long: Duration) {
        if too_long >= STOOD_STILL {
            self.since += too_long;
            self.went_on = Some(Instant::now());
        }
    }
}

#[derive(Clone, Copy)]
struct Watch<'a> {
    answered: Option<&'a AtomicBool>,
    heard: Option<&'a Mutex<Instant>>,
    output: Option<[&'a Drained; 2]>,
}

impl Watch<'_> {
    fn since(self, started: Instant) -> Instant {
        self.heard.map_or(started, |heard| {
            *heard.lock().unwrap_or_else(PoisonError::into_inner)
        })
    }

    fn has_all_output(self) -> bool {
        let mut output = self.output.into_iter().flatten();
        output.all(JoinHandle::is_finished)
    }
}

fn supervise(
    child: &mut ProcessTree,
    limits: Limits,
    slot: u64,
    tool: &str,
    watch: Watch<'_>,
    spent: &mut Busy,
) -> std::io::Result<Result<ExitStatus, End>> {
    let started = Instant::now();
    let mut waiting = Waiting::new();
    let mut silent = None;
    let mut ended = None;
    let watched = limits.memory.is_some() || budget().is_some();
    let mut measured = started;
    let mut turn = limits
        .time
        .map(|limit| Turn::new(limit, watch.since(started)));
    loop {
        if let Some(status) = child.try_wait()? {
            if watch.has_all_output() {
                return Ok(Ok(status));
            }
            _ = ended.get_or_insert_with(Instant::now);
        }
        if watch
            .answered
            .is_some_and(|answered| answered.load(Ordering::Acquire))
            && silent.get_or_insert_with(Instant::now).elapsed() >= GRACE
        {
            child.kill();
        }
        if (watched || turn.is_some()) && measured.elapsed() >= MEMORY_EVERY {
            measured = Instant::now();
            spent.looked = Some(measured);
            let Usage { look, rss, times } = group_usage(child, started);
            let busy = spent.add(times);
            let since = watch.since(started);
            let since = waiting.went_on.map_or(since, |went_on| since.max(went_on));
            let stop = turn
                .as_mut()
                .and_then(|turn| turn.ran_out(since, look, busy))
                .or_else(|| {
                    record(slot, tool, rss);
                    let limit = limits.memory?;
                    (rss > limit.saturating_mul(MIB)).then_some(Reason::Memory(limit))
                })
                .map(End::Stopped)
                .or_else(|| gives_way(slot).then_some(End::Crowded(rss)));
            if let Some(stop) = stop
                && !has_just_ended(child, watch, ended)?
            {
                return Ok(Err(stop));
            }
        }
        waiting.sleep(ended.map_or_else(|| pause(started.elapsed()), pause_after_the_end));
    }
}

fn has_just_ended(
    child: &mut ProcessTree,
    watch: Watch<'_>,
    ended: Option<Instant>,
) -> std::io::Result<bool> {
    Ok(child.try_wait()?.is_some() && (ended.is_none() || watch.has_all_output()))
}

const BUSY_PART: u32 = 100;

const HUNG_AFTER: u32 = 30;

#[derive(Default)]
struct Busy {
    seen: BTreeMap<u32, Duration>,
    total: Duration,
    looked: Option<Instant>,
}

impl Busy {
    fn add(&mut self, running: Vec<(u32, Duration)>) -> Duration {
        for (pid, time) in running {
            let before = self.seen.insert(pid, time).filter(|before| *before <= time);
            let more = time.saturating_sub(before.unwrap_or_default());
            self.total = self.total.saturating_add(more);
        }
        self.total
    }

    fn at_most_since(&self, started: Instant) -> Duration {
        self.total
            .saturating_add(self.looked.unwrap_or(started).elapsed())
    }
}

struct Clock {
    limit: Duration,
    mark: (Duration, Duration),
}

impl Clock {
    const fn new(limit: Duration) -> Self {
        Self {
            limit,
            mark: (Duration::ZERO, Duration::ZERO),
        }
    }

    fn overspent(&self, busy: Duration) -> Option<Reason> {
        (busy >= self.limit).then_some(Reason::Cpu(self.limit))
    }

    fn ran_out(&mut self, wall: Duration, busy: Duration) -> Option<Reason> {
        if let Some(reason) = self.overspent(busy) {
            return Some(reason);
        }
        if wall < self.limit {
            return None;
        }
        let longest = self.limit.saturating_mul(HUNG_AFTER);
        if wall >= longest {
            return Some(Reason::Time(longest));
        }
        let (since, before) = self.mark;
        if busy.saturating_sub(before) >= self.limit / BUSY_PART {
            self.mark = (wall, busy);
            return None;
        }
        (wall.saturating_sub(since) >= self.limit).then_some(Reason::Time(self.limit))
    }
}

#[derive(Clone, Copy)]
struct Look {
    at: Instant,
    listed_at: Instant,
}

const LONGEST_GAP: Duration = Duration::from_millis(500);

struct Turn {
    since: Instant,
    looked: Instant,
    observed: Duration,
    before: Duration,
    listed_at: Option<Instant>,
    clock: Clock,
}

impl Turn {
    const fn new(limit: Duration, since: Instant) -> Self {
        Self {
            since,
            looked: since,
            observed: Duration::ZERO,
            before: Duration::ZERO,
            listed_at: None,
            clock: Clock::new(limit),
        }
    }

    fn ran_out(&mut self, since: Instant, look: Look, busy: Duration) -> Option<Reason> {
        if look.at < since {
            return None;
        }
        let new_list = self.listed_at.replace(look.listed_at) != Some(look.listed_at);
        if since != self.since {
            self.since = since;
            self.observed = Duration::ZERO;
            self.before = busy;
            self.clock = Clock::new(self.clock.limit);
        }
        let gap = look.at.saturating_duration_since(self.looked.max(since));
        self.looked = look.at;
        self.observed += gap.min(LONGEST_GAP);
        let busy = busy.saturating_sub(self.before);
        if new_list {
            self.clock.ran_out(self.observed, busy)
        } else {
            self.clock.overspent(busy)
        }
    }
}

pub(crate) struct Patience {
    started: Instant,
    turn: Turn,
    spent: Busy,
    waits_for_others: bool,
}

impl Patience {
    pub(crate) fn new(limit: Duration, waits_for_others: bool) -> Self {
        let started = Instant::now();
        Self {
            started,
            turn: Turn::new(limit, started),
            spent: Busy::default(),
            waits_for_others,
        }
    }

    pub(crate) fn is_over(&mut self, child: &ProcessTree) -> bool {
        let Usage { look, times, .. } = group_usage(child, self.started);
        let busy = if self.waits_for_others {
            Duration::ZERO
        } else {
            self.spent.add(times)
        };
        let ran_out = self.turn.ran_out(self.started, look, busy).is_some();
        ran_out && self.turn.observed >= self.turn.clock.limit
    }
}

struct Usage {
    look: Look,
    rss: u64,
    times: Vec<(u32, Duration)>,
}

fn memory_and_time() -> sysinfo::ProcessRefreshKind {
    sysinfo::ProcessRefreshKind::nothing()
        .without_tasks()
        .with_memory()
        .with_cpu()
}

#[cfg(target_os = "linux")]
pub(crate) fn proc_shows_own_numbers() -> bool {
    static SHOWN: OnceLock<bool> = OnceLock::new();
    *SHOWN.get_or_init(|| {
        std::fs::read_link("/proc/self")
            .is_ok_and(|own| own.to_str() == Some(&*std::process::id().to_string()))
    })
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
fn group_usage(tree: &ProcessTree, _: Instant) -> Usage {
    static LISTED: Mutex<Option<(Instant, Vec<u32>)>> = Mutex::new(None);
    let leader = tree.id();
    let mut listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = listed
        .take()
        .filter(|(listed_at, _)| listed_at.elapsed() < MEMORY_EVERY)
        .unwrap_or_else(|| {
            let shown = proc_shows_own_numbers().then(process_ids);
            (Instant::now(), shown.unwrap_or_default())
        });
    let members: Vec<sysinfo::Pid> = fresh
        .1
        .iter()
        .filter(|pid| in_group(**pid, leader))
        .map(|pid| sysinfo::Pid::from_u32(*pid))
        .collect();
    let listed_at = fresh.0;
    *listed = Some(fresh);
    drop(listed);
    let mut system = sysinfo::System::new();
    let at = Instant::now();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&members),
        true,
        memory_and_time(),
    );
    let still = members.iter().filter(|pid| in_group(pid.as_u32(), leader));
    let (rss, times) = total(still.filter_map(|pid| system.process(*pid)));
    let look = Look { at, listed_at };
    Usage { look, rss, times }
}

fn total<'a>(processes: impl Iterator<Item = &'a sysinfo::Process>) -> (u64, Vec<(u32, Duration)>) {
    processes.fold((0, Vec::new()), |(memory, mut times), process| {
        times.push((
            process.pid().as_u32(),
            Duration::from_millis(process.accumulated_cpu_time()),
        ));
        (memory.saturating_add(process.memory()), times)
    })
}

#[cfg(windows)]
fn group_usage(tree: &ProcessTree, started: Instant) -> Usage {
    let at = Instant::now();
    let mut usage = memory_of_the_job(tree).map_or_else(
        || sampled_usage(tree.id(), started),
        |rss| Usage {
            look: Look { at, listed_at: at },
            rss,
            times: Vec::new(),
        },
    );
    if let Some(time) = tree.processor_time() {
        usage.times = vec![(tree.id(), time)];
    }
    usage
}

#[cfg(windows)]
fn memory_of_the_job(tree: &ProcessTree) -> Option<u64> {
    let members = tree.members()?;
    let mut held = sysinfo::System::new();
    _ = held.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&members),
        true,
        sysinfo::ProcessRefreshKind::nothing()
            .without_tasks()
            .with_memory(),
    );
    let measured = held.processes().iter();
    let measured = measured.map(|(pid, process)| (*pid, process.memory()));
    Some(still_ours(measured, &tree.members()?))
}

#[cfg(any(windows, test))]
fn still_ours(
    measured: impl Iterator<Item = (sysinfo::Pid, u64)>,
    members: &[sysinfo::Pid],
) -> u64 {
    measured
        .filter(|(pid, _)| members.contains(pid))
        .map(|(_, memory)| memory)
        .fold(0, u64::saturating_add)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn group_usage(tree: &ProcessTree, started: Instant) -> Usage {
    sampled_usage(tree.id(), started)
}

#[cfg(not(target_os = "linux"))]
fn sampled_usage(leader: u32, leader_started: Instant) -> Usage {
    struct Sample {
        system: sysinfo::System,
        listed_at: Instant,
        stale_at: Instant,
    }
    static SAMPLE: Mutex<Option<Sample>> = Mutex::new(None);
    let mut slot = SAMPLE.lock().unwrap_or_else(PoisonError::into_inner);
    let started = Instant::now();
    let sample = slot.get_or_insert_with(|| Sample {
        system: sysinfo::System::new(),
        listed_at: started,
        stale_at: started,
    });
    if started >= sample.stale_at {
        _ = sample.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            memory_and_time(),
        );
        let spent = started.elapsed();
        sample.listed_at = started;
        sample.stale_at = started + MEMORY_EVERY.max(spent.saturating_mul(SCAN_SHARE));
    }
    let members = if sample.listed_at < leader_started {
        vec![sysinfo::Pid::from_u32(leader)]
    } else {
        group_members(&sample.system, leader)
    };
    let look = Look {
        at: Instant::now(),
        listed_at: sample.listed_at,
    };
    _ = sample.system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&members),
        true,
        memory_and_time(),
    );
    let still = members.iter();
    #[cfg(unix)]
    let still = still.filter(|pid| in_group(pid.as_u32(), leader));
    let (rss, times) = total(still.filter_map(|pid| sample.system.process(*pid)));
    drop(slot);
    Usage { look, rss, times }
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
fn group_members(system: &sysinfo::System, leader: u32) -> Vec<sysinfo::Pid> {
    let first = sysinfo::Pid::from_u32(leader);
    system
        .processes()
        .keys()
        .filter(|pid| **pid != first && in_group(pid.as_u32(), leader))
        .copied()
        .chain([first])
        .collect()
}

#[cfg(windows)]
fn group_members(system: &sysinfo::System, leader: u32) -> Vec<sysinfo::Pid> {
    family(&running(system), BTreeSet::from([leader]))
        .into_iter()
        .map(sysinfo::Pid::from_u32)
        .collect()
}

type Processes = BTreeMap<u32, (Option<u32>, u64)>;

fn running(system: &sysinfo::System) -> Processes {
    system
        .processes()
        .iter()
        .map(|(pid, process)| {
            let parent = process.parent().map(sysinfo::Pid::as_u32);
            (pid.as_u32(), (parent, process.start_time()))
        })
        .collect()
}

#[cfg(any(windows, test))]
fn family(running: &Processes, mut family: BTreeSet<u32>) -> BTreeSet<u32> {
    loop {
        let is_child = |parent: u32, started: u64| {
            family.contains(&parent)
                && running
                    .get(&parent)
                    .is_some_and(|(_, before)| *before <= started)
        };
        let children: Vec<u32> = running
            .iter()
            .filter(|(pid, (parent, started))| {
                !family.contains(pid) && parent.is_some_and(|parent| is_child(parent, *started))
            })
            .map(|(pid, _)| *pid)
            .collect();
        if children.is_empty() {
            return family;
        }
        family.extend(children);
    }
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
    let held = IN_PROCESS.held();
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
        fits(&live, &peaks, tool, needed, held, budget())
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
    held: u64,
    budget: Option<u64>,
) -> bool {
    let Some(budget) = budget else {
        return true;
    };
    if live.is_empty() && held == 0 {
        return true;
    }
    let estimate = |tool: &str| {
        let least = if tool == "java" { LEAST_JAVA } else { LEAST };
        peaks.get(tool).copied().unwrap_or(0).max(least)
    };
    let reserved = live
        .iter()
        .map(|(tool, rss)| (*rss).max(estimate(tool)))
        .fold(held, u64::saturating_add);
    reserved.saturating_add(estimate(tool).max(needed)) <= budget
}

fn record(slot: u64, tool: &str, rss: u64) {
    heavy::say_if_heavy(tool, rss);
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

pub(crate) fn random() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::hash::RandomState::new().build_hasher().finish()
}

fn unused_folder() -> PathBuf {
    let name = format!("rasp-{:08x}", random() >> 32_u32);
    let usual = tempfile::env::temp_dir();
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
    let mut left: Vec<(u32, &Path, usize)> = companions
        .iter()
        .map(|(id, folder)| (*id, *folder, 0))
        .collect();
    let started = Instant::now();
    while started.elapsed() < TIDY_WITHIN && !hurry() {
        left.retain_mut(|(id, folder, gone)| {
            *gone = if folder.exists() { 0 } else { *gone + 1 };
            *gone < GONE_FOR && runs(*id)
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
        command: impl Fn(&Path) -> std::io::Result<Command>,
    ) -> std::io::Result<Self> {
        watch_signals();
        rasp_write::once_a_program_can_start(|| Self::start_now(&command))
    }

    fn start_now(command: impl Fn(&Path) -> std::io::Result<Command>) -> std::io::Result<Self> {
        let starting = STARTING.pass();
        let mut companions = COMPANIONS.lock().unwrap_or_else(PoisonError::into_inner);
        if rasp_ends() {
            drop((companions, starting));
            crate::crash::stay_here();
        }
        let scratch = unused_folder();
        let mut command = command(&scratch)?;
        let tree = crate::tools::managed::spawn_now(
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
        thread::scope(|scope| {
            let asked = thread::Builder::new().spawn_scoped(scope, asking)?;
            asked
                .join()
                .unwrap_or_else(|_| Err(ErrorKind::BrokenPipe.into()))
        })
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

pub(crate) type Blocked = RwLockWriteGuard<'static, ()>;

#[cfg(unix)]
pub(crate) type Undo = Box<dyn FnOnce(&Blocked) + Send>;

#[cfg(unix)]
static BEFORE_STOP: Mutex<Option<Undo>> = Mutex::new(None);

#[cfg(unix)]
pub(crate) fn before_stop(undo: Undo) {
    watch_signals();
    *BEFORE_STOP.lock().unwrap_or_else(PoisonError::into_inner) = Some(undo);
}

#[cfg(unix)]
pub(crate) fn finish(last: impl FnOnce(), then: Option<Undo>) {
    let mut undo = BEFORE_STOP.lock().unwrap_or_else(PoisonError::into_inner);
    last();
    *undo = then;
}

#[cfg(windows)]
fn kill_families(leaders: &BTreeSet<u32>) {
    leaders.iter().copied().for_each(kill_group);
}

#[cfg(unix)]
fn kill_families(leaders: &BTreeSet<u32>) {
    use nix::sys::signal::Signal::{SIGKILL, SIGSTOP};
    use rustix::process::Signal;

    let leaders: BTreeSet<u32> = leaders
        .iter()
        .copied()
        .filter(|id| is_a_child(*id))
        .collect();
    for leader in &leaders {
        signal(*leader, Signal::STOP);
    }
    let mut found = leaders.clone();
    let mut generations = Vec::new();
    loop {
        let fresh = children_of(&found);
        if fresh.is_empty() {
            break;
        }
        signal_all(&fresh, |pid| is_a_child_of(pid, &found), SIGSTOP);
        found.extend(fresh.iter().map(|pid| pid.as_raw().cast_unsigned()));
        generations.push(fresh);
    }
    for children in generations.iter().rev() {
        let kill = || signal_all(children, |pid| is_a_child_of(pid, &found), SIGKILL);
        #[cfg(target_os = "macos")]
        until_they_ended(children, kill);
        #[cfg(not(target_os = "macos"))]
        kill();
    }
    for leader in leaders {
        signal(leader, Signal::KILL);
    }
}

#[cfg(target_os = "macos")]
fn until_they_ended(members: &[nix::unistd::Pid], kill: impl FnOnce()) {
    use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
    const PATIENCE: Duration = Duration::from_secs(1);

    let ends = Kqueue::new().ok();
    let end_of = |pid: &nix::unistd::Pid| {
        let end = KEvent::new(
            usize::try_from(pid.as_raw()).ok()?,
            EventFilter::EVFILT_PROC,
            EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
            FilterFlag::NOTE_EXIT,
            0,
            0,
        );
        let watched = ends.as_ref()?.kevent(&[end], &mut [], None);
        watched.is_ok().then_some(end)
    };
    let mut running: Vec<KEvent> = members.iter().filter_map(end_of).collect();
    kill();
    let asked = Instant::now();
    while let Some(ends) = ends.as_ref().filter(|_| !running.is_empty()) {
        let left = PATIENCE.saturating_sub(asked.elapsed());
        let left = nix::sys::time::TimeSpec::from_duration(left);
        let Ok(ended @ 1..) = ends.kevent(&[], &mut running, Some(*left.as_ref())) else {
            return;
        };
        running.truncate(running.len().saturating_sub(ended));
    }
}

#[cfg(unix)]
fn children_of(parents: &BTreeSet<u32>) -> Vec<nix::unistd::Pid> {
    #[cfg(target_os = "linux")]
    if !proc_shows_own_numbers() {
        return Vec::new();
    }
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing().without_tasks(),
    );
    running(&system)
        .into_iter()
        .filter(|(pid, (parent, _))| {
            !parents.contains(pid) && parent.is_some_and(|parent| parents.contains(&parent))
        })
        .filter_map(|(pid, _)| i32::try_from(pid).ok())
        .map(nix::unistd::Pid::from_raw)
        .collect()
}

#[cfg(unix)]
fn is_a_child_of(pid: nix::unistd::Pid, parents: &BTreeSet<u32>) -> bool {
    let pid = sysinfo::Pid::from_u32(pid.as_raw().cast_unsigned());
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().without_tasks(),
    );
    system
        .process(pid)
        .and_then(sysinfo::Process::parent)
        .is_some_and(|parent| parents.contains(&parent.as_u32()))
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

pub(crate) fn held_within<T>(mutex: &Mutex<T>, patience: Duration) -> Option<MutexGuard<'_, T>> {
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

pub(crate) fn end_all(nothing_starts: bool, written: Option<&Blocked>) {
    end_the_tools(nothing_starts, written);
    #[cfg(unix)]
    if let Some(written) = written {
        drop(undo_before_the_stop(written));
    }
    end_the_rest();
}

fn end_the_tools(nothing_starts: bool, written: Option<&Blocked>) {
    let stop = || {
        end_the_running();
        if !nothing_starts {
            wait_for_the_starting();
        }
        if let Ok(running) = UNLIMITED.lock() {
            kill_families(&running);
        }
        if let Some(running) = held_within(&WHOLE_PROJECT, LONGEST_END) {
            stop_whole_projects(&running);
        }
        remove_leftovers();
    };
    crate::write::end_trials(stop, written);
    if let Some(build) = held_within(&BUILDING, LONGEST_END).and_then(|build| *build) {
        kill_group(build);
    }
}

#[cfg(unix)]
fn undo_before_the_stop(written: &Blocked) -> Option<MutexGuard<'static, Option<Undo>>> {
    let mut undo = held_within(&BEFORE_STOP, LONGEST_END)?;
    if let Some(undo) = undo.take() {
        undo(written);
    }
    Some(undo)
}

fn end_the_rest() {
    #[cfg(unix)]
    if let Some(sessions) = held_within(&SESSIONS, LONGEST_END) {
        let ids: Vec<u32> = sessions.keys().copied().collect();
        let time = sessions.values().max().copied().unwrap_or_default();
        ids.iter().copied().for_each(ask_to_end);
        _ = end_sessions(&ids, time);
    }
    remove_leftovers();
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
pub(crate) const fn interrupted() -> bool {
    false
}

#[cfg(not(unix))]
pub(crate) const fn end_by(_: i32) {}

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
static HEEDED: OnceLock<Vec<i32>> = OnceLock::new();

#[cfg(unix)]
pub(crate) fn ending() -> &'static [i32] {
    HEEDED.get_or_init(heeded)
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
    let seen = Arc::new(AtomicBool::new(false));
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
    let ignored = ignored(&status);
    ENDING_SIGNALS
        .into_iter()
        .filter(|signal| !holds(ignored, *signal))
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn stopping() -> Option<i32> {
    static HEEDED: OnceLock<bool> = OnceLock::new();
    let signal = signal_hook::consts::SIGTSTP;
    let is_heeded = HEEDED.get_or_init(|| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        !holds(ignored(&status), signal)
    });
    is_heeded.then_some(signal)
}

#[cfg(target_os = "macos")]
const fn stopping() -> Option<i32> {
    Some(signal_hook::consts::SIGTSTP)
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
fn ignored(status: &str) -> u64 {
    status
        .split_once("\nSigIgn:")
        .and_then(|(_, rest)| rest.lines().next())
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .unwrap_or_default()
}

#[cfg(all(unix, any(test, not(target_os = "macos"))))]
const fn holds(mask: u64, signal: i32) -> bool {
    mask >> (signal - 1) & 1 == 1
}

#[cfg(unix)]
pub(crate) fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

#[cfg(unix)]
pub(crate) fn note_signals() -> std::io::Result<Vec<(i32, std::os::fd::OwnedFd)>> {
    let note = |signal: &i32| {
        let (reader, writer) = std::io::pipe()?;
        _ = signal_hook::low_level::pipe::register(*signal, writer)?;
        Ok((*signal, reader.into()))
    };
    ending().iter().map(note).collect()
}

#[cfg(unix)]
pub(crate) fn heed(signals: Vec<i32>) {
    drop(HEEDED.set(signals));
}

#[cfg(unix)]
pub(crate) fn end_by(signal: i32) {
    if std::process::id() == 1 {
        signal_hook::low_level::exit(128 + signal);
    }
    if stops_whole_projects() {
        kill_own_group();
    }
    leave_no_memory_image();
    drop(signal_hook::low_level::emulate_default_handler(signal));
}

#[cfg(target_os = "linux")]
fn leave_no_memory_image() {
    use rustix::process::{DumpableBehavior, set_dumpable_behavior};
    _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
}

#[cfg(all(unix, not(target_os = "linux")))]
fn leave_no_memory_image() {
    use nix::sys::resource::{Resource, setrlimit};
    _ = setrlimit(Resource::RLIMIT_CORE, 0, 0);
}

#[cfg(unix)]
pub(crate) fn watch_signals() {
    static WATCHING: std::sync::Once = std::sync::Once::new();
    static ALONE: AtomicBool = AtomicBool::new(true);
    WATCHING.call_once(|| {
        use signal_hook::flag;
        let heard = ending().iter().copied().chain(stopping());
        let Ok(mut signals) = signal_hook::iterator::Signals::new(heard) else {
            return;
        };
        for signal in ending().iter().copied() {
            drop(flag::register(signal, &INTERRUPTED));
        }
        let watching = thread::Builder::new()
            .name("rasp-signals".to_owned())
            .spawn(move || {
                let unanswered = |signal: &i32| {
                    if Some(*signal) == stopping() {
                        still::stand_still();
                        return false;
                    }
                    !crate::watch::answers(*signal)
                };
                if let Some(signal) = signals.forever().find(unanswered) {
                    INTERRUPTED.store(true, Ordering::SeqCst);
                    let tasks = still::Tasks::now(signal);
                    let idle = STARTING.close(LONGEST_START_AT_AN_END);
                    end_the_tools(idle.is_some(), None);
                    let written = rasp_write::wait_and_block();
                    let undone = undo_before_the_stop(&written);
                    end_the_rest();
                    if let Some(tasks) = tasks {
                        tasks.end();
                    }
                    crate::crash::remove_temporary();
                    let_the_attendant_go();
                    end_by(signal);
                    drop((undone, written, idle));
                }
            });
        if watching.is_err() {
            for signal in ending().iter().copied().chain(stopping()) {
                drop(flag::register_conditional_default(signal, &ALONE));
            }
        }
    });
}

#[cfg(test)]
mod ending_tests;

#[cfg(test)]
mod numbers_tests;

#[cfg(test)]
mod pause_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_starts_once_the_gate_is_closed() {
        let gate = super::Entry(std::sync::RwLock::new(()));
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
        assert!(super::holds(super::ignored(status), 1));
        assert!(super::holds(super::ignored(status), 2));
        assert!(!super::holds(super::ignored(status), 15));
        assert!(!super::holds(super::ignored(""), 1));
    }

    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use super::{Busy, Clock, LEAST_JAVA, Look, MIB, Reason, Turn, fits, half_available, pause};

    fn stopped(looks: &[(u64, u64)]) -> Vec<&'static str> {
        let mut clock = Clock::new(Duration::from_secs(100));
        looks
            .iter()
            .map(|&(wall, busy)| {
                match clock.ran_out(Duration::from_secs(wall), Duration::from_secs(busy)) {
                    None => "runs",
                    Some(Reason::Cpu(_)) => "used its processor time",
                    Some(Reason::Time(_)) => "stands still",
                    Some(Reason::Memory(_)) => "too large",
                    Some(Reason::Depth) => "too deep",
                }
            })
            .collect()
    }

    #[test]
    fn a_child_that_waits_for_a_busy_machine_is_not_stopped() {
        assert_eq!(
            stopped(&[
                (99, 20),
                (100, 30),
                (200, 40),
                (900, 50),
                (901, 99),
                (902, 100)
            ]),
            [
                "runs",
                "runs",
                "runs",
                "runs",
                "runs",
                "used its processor time"
            ]
        );
    }

    #[test]
    fn a_process_older_than_its_parent_is_no_child() {
        let running = BTreeMap::from([
            (10, (Some(1), 100)),
            (11, (Some(10), 100)),
            (12, (Some(11), 105)),
            (13, (Some(10), 40)),
            (14, (Some(13), 120)),
            (15, (Some(9), 130)),
        ]);
        assert_eq!(super::family(&running, [10].into()), [10, 11, 12].into());
        assert_eq!(super::family(&running, [9].into()), [9].into());
    }

    #[test]
    fn memory_counts_only_for_processes_that_are_still_in_the_job() {
        let pid = sysinfo::Pid::from_u32;
        let measured = [(pid(4), 40), (pid(8), 800), (pid(12), 12)];
        let after = [pid(4), pid(12), pid(16)];
        assert_eq!(super::still_ours(measured.into_iter(), &after), 52);
        assert_eq!(super::still_ours(measured.into_iter(), &[]), 0);
    }

    #[test]
    fn a_child_on_several_cores_is_stopped_at_the_same_processor_time() {
        assert_eq!(
            stopped(&[(30, 99), (31, 100)]),
            ["runs", "used its processor time"]
        );
    }

    #[test]
    fn a_child_that_only_ticks_is_stopped_in_the_end() {
        assert_eq!(
            stopped(&[(100, 1), (200, 2), (2999, 30), (3000, 31)]),
            ["runs", "runs", "runs", "stands still"]
        );
    }

    #[test]
    fn a_child_stands_still_only_when_the_list_of_its_processes_is_new() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut turn = Turn::new(Duration::from_secs(3), start);
        let mut last = (0, 0, 0);
        let mut look = |since, at, listed_at, busy| {
            let (seen, listed_before, busy_before) = last;
            for tenth in seen * 10 + 1..at * 10 {
                let look = Look {
                    at: start + Duration::from_millis(tenth * 100),
                    listed_at: after(listed_before),
                };
                let reason = turn.ran_out(after(since), look, Duration::from_secs(busy_before));
                assert!(reason.is_none(), "{tenth}");
            }
            last = (at, listed_at, busy);
            let (at, listed_at) = (after(at), after(listed_at));
            turn.ran_out(
                after(since),
                Look { at, listed_at },
                Duration::from_secs(busy),
            )
        };
        assert!(look(0, 1, 1, 0).is_none());
        assert!(look(0, 4, 1, 0).is_none());
        assert!(look(0, 5, 5, 2).is_none());
        assert!(look(7, 6, 6, 2).is_none());
        assert!(look(7, 7, 6, 4).is_none());
        assert!(look(7, 9, 6, 6).is_none());
        assert!(matches!(
            look(7, 10, 6, 7),
            Some(Reason::Cpu(limit)) if limit == Duration::from_secs(3)
        ));
        assert!(look(11, 11, 11, 7).is_none());
        assert!(look(11, 14, 11, 7).is_none());
        assert!(matches!(
            look(11, 14, 14, 7),
            Some(Reason::Time(limit)) if limit == Duration::from_secs(3)
        ));
    }

    fn first_stop(looks: impl Iterator<Item = u64>, busy: Duration) -> Option<(u64, Reason)> {
        let start = Instant::now();
        let mut turn = Turn::new(Duration::from_secs(3), start);
        looks.into_iter().find_map(|millis| {
            let at = start + Duration::from_millis(millis);
            let look = Look { at, listed_at: at };
            Some((millis, turn.ran_out(start, look, busy)?))
        })
    }

    #[test]
    fn a_process_that_hangs_is_stopped_after_the_time_it_was_watched() {
        for every in [100, 250, 500] {
            let looks = (1..).map(|look| look * every);
            assert!(
                matches!(
                    first_stop(looks, Duration::ZERO),
                    Some((3000, Reason::Time(limit))) if limit == Duration::from_secs(3)
                ),
                "{every}"
            );
        }
    }

    #[test]
    fn time_in_which_rasp_itself_stood_still_stops_nobody() {
        for gap in [3_000, 60_000, 3_600_000] {
            let before = (1..=10).map(|look| look * 100);
            let after = (0..).map(|look| 1_000 + gap + look * 100);
            let stop = first_stop(before.chain(after), Duration::ZERO);
            assert!(
                matches!(stop, Some((at, Reason::Time(_))) if at == 1_000 + gap + 1_500),
                "{gap}"
            );
            assert!(first_stop([gap].into_iter(), Duration::ZERO).is_none());
            assert!(matches!(
                first_stop([gap].into_iter(), Duration::from_secs(3)),
                Some((_, Reason::Cpu(_)))
            ));
        }
    }

    #[test]
    fn the_time_of_processes_that_ended_still_counts() {
        let mut spent = Busy::default();
        let seconds = Duration::from_secs;
        assert_eq!(spent.add(vec![(1, seconds(3))]), seconds(3));
        assert_eq!(
            spent.add(vec![(1, seconds(3)), (2, seconds(4))]),
            seconds(7)
        );
        assert_eq!(spent.add(vec![(3, seconds(5))]), seconds(12));
        assert_eq!(spent.add(Vec::new()), seconds(12));
        assert_eq!(spent.add(vec![(1, seconds(2))]), seconds(14));
        assert_eq!(spent.add(vec![(1, seconds(5))]), seconds(17));
    }

    #[test]
    fn a_child_that_stands_still_is_stopped() {
        assert_eq!(stopped(&[(100, 0)]), ["stands still"]);
        assert_eq!(
            stopped(&[(100, 40), (199, 40), (200, 40)]),
            ["runs", "runs", "stands still"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_run_that_ends_waits_for_a_stop_that_is_under_way() {
        use std::sync::PoisonError;
        use std::sync::atomic::{AtomicBool, Ordering};

        let ended = AtomicBool::new(false);
        let under_way = super::BEFORE_STOP
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::thread::scope(|scope| {
            let end = scope.spawn(|| super::finish(|| ended.store(true, Ordering::SeqCst), None));
            std::thread::sleep(Duration::from_millis(50));
            assert!(!ended.load(Ordering::SeqCst));
            drop(under_way);
            end.join().unwrap();
        });
        assert!(ended.load(Ordering::SeqCst));
    }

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
        assert!(fits(&[], &peaks, "clang-tidy", 0, 0, Some(MIB)));
        assert!(fits(
            &[("clang-tidy", 50 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            0,
            budget
        ));
        assert!(fits(
            &[("clang-tidy", 50 * MIB), ("clang-tidy", 50 * MIB)],
            &peaks,
            "clang-tidy",
            0,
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
            0,
            budget
        ));
        assert!(!fits(
            &[("clang-tidy", 1200 * MIB), ("clang-tidy", 300 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            0,
            budget
        ));
        _ = peaks.insert("clang-tidy".to_owned(), 1500 * MIB);
        assert!(!fits(
            &[("clang-tidy", 100 * MIB)],
            &peaks,
            "clang-tidy",
            0,
            0,
            budget
        ));
        assert!(fits(&[("shfmt", 10 * MIB)], &peaks, "shfmt", 0, 0, budget));
        assert!(fits(
            &[("clang-tidy", 4096 * MIB), ("clang-tidy", 4096 * MIB)],
            &peaks,
            "clang-tidy",
            0,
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
        assert!(fits(&live, &peaks, "clang-format", 0, 0, budget));
        assert!(!fits(&live, &peaks, "clang-format", 2100 * MIB, 0, budget));
        assert!(fits(&[], &peaks, "clang-format", 9000 * MIB, 0, budget));
    }

    #[test]
    fn java_processes_started_together_reserve_what_one_grows_to() {
        let peaks = BTreeMap::from([("java".to_owned(), 40 * MIB)]);
        let budget = Some(3 * LEAST_JAVA);
        let running = [("java", 0), ("java", 40 * MIB), ("java", 0)];
        assert!(fits(&running[..2], &peaks, "java", 0, 0, budget));
        assert!(!fits(&running, &peaks, "java", 0, 0, budget));
        assert!(fits(&[], &peaks, "java", 0, 0, Some(MIB)));
        assert!(!fits(&[], &peaks, "java", 0, MIB, Some(MIB)));
        assert!(!fits(
            &running[..1],
            &peaks,
            "java",
            0,
            2 * LEAST_JAVA,
            budget
        ));
    }
}

#[cfg(test)]
mod gate_tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::Gate;

    #[test]
    fn a_second_large_file_waits_until_the_budget_has_room() {
        let gate = Gate::new();
        let entered = AtomicBool::new(false);
        let first = gate.hold(60, Some(100), || 0);
        std::thread::scope(|scope| {
            let second = scope.spawn(|| {
                let _held = gate.hold(60, Some(100), || 0);
                entered.store(true, Ordering::SeqCst);
            });
            std::thread::sleep(Duration::from_millis(100));
            assert!(!entered.load(Ordering::SeqCst));
            drop(first);
            second.join().unwrap();
        });
        assert!(entered.load(Ordering::SeqCst));
        assert_eq!(gate.held(), 0);
    }

    #[test]
    fn a_file_larger_than_the_budget_runs_alone() {
        let gate = Gate::new();
        let held = gate.hold(500, Some(100), || 90);
        assert_eq!(gate.held(), 500);
        drop(held);
        assert_eq!(gate.held(), 0);
    }
}
