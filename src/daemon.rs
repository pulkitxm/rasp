use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use clap::Subcommand;
use interprocess::ConnectWaitMode;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ConnectOptions, ListenerOptions, Name, Stream};
use serde::{Deserialize, Serialize};

use crate::engine::{Outcome, Request};

const LOCK_FILE: &str = "daemon.lock";
const LOG_FILE: &str = "daemon.log";
const SOCKET_FILE: &str = "daemon.sock";
const MAX_SOCKET_PATH: usize = 100;
const PING_TIMEOUT: Duration = Duration::from_secs(2);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const IDLE_TIMEOUT: Duration = Duration::from_mins(30);
const START_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const SAVE_EVERY: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, Subcommand)]
pub(crate) enum DaemonCommand {
    #[command(about = "Start a warm daemon for this project in the background")]
    Start,
    #[command(about = "Stop the daemon for this project")]
    Stop,
    #[command(about = "Show whether the daemon for this project is running")]
    Status {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Run the daemon in the foreground", hide = true)]
    Serve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tool {
    Check,
    Spell,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Message {
    Ping,
    Stop,
    Run { build: String, job: Job },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Job {
    tool: Tool,
    start: PathBuf,
    config: Option<PathBuf>,
    paths: Vec<PathBuf>,
    only: Option<Vec<PathBuf>>,
    fix: bool,
    rules: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Reply {
    Status(Status),
    Stopping,
    Done(Box<Outcome>),
    Failed { message: String },
}

#[derive(Debug, Serialize, Deserialize)]
struct Status {
    pid: u32,
    root: PathBuf,
    build: String,
    uptime_secs: u64,
    requests: u64,
    watching: bool,
}

#[derive(Debug, Clone)]
struct Paths {
    dir: PathBuf,
    lock: PathBuf,
    log: PathBuf,
    socket: PathBuf,
}

impl Paths {
    fn new(dir: PathBuf) -> Self {
        let tag = format!(
            "rasp-{:016x}",
            twox_hash::XxHash3_64::oneshot(dir.as_os_str().as_encoded_bytes())
        );
        let preferred = dir.join(SOCKET_FILE);
        let socket = if preferred.as_os_str().len() <= MAX_SOCKET_PATH {
            preferred
        } else {
            std::env::temp_dir().join(format!("{tag}.sock"))
        };
        Self {
            lock: dir.join(LOCK_FILE),
            log: dir.join(LOG_FILE),
            socket,
            dir,
        }
    }

    fn of(root: &Path) -> Result<Self> {
        crate::cache::repo_dir(root)
            .map(Self::new)
            .context("cannot find the user cache directory")
    }

    #[cfg(windows)]
    fn name(&self) -> Result<Name<'static>> {
        use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
        let tag = format!(
            "rasp-{:016x}",
            twox_hash::XxHash3_64::oneshot(self.dir.as_os_str().as_encoded_bytes())
        );
        Ok(tag.to_ns_name::<GenericNamespaced>()?)
    }

    #[cfg(not(windows))]
    fn name(&self) -> Result<Name<'static>> {
        use interprocess::local_socket::{GenericFilePath, ToFsName as _};
        if self.socket.as_os_str().len() > MAX_SOCKET_PATH {
            bail!(
                "the daemon socket path {} is too long",
                self.socket.display()
            );
        }
        Ok(self
            .socket
            .clone()
            .to_fs_name::<GenericFilePath>()?
            .into_owned())
    }

    fn running(&self) -> bool {
        File::open(&self.lock)
            .is_ok_and(|file| matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
    }

    #[cfg(unix)]
    fn socket_is_ours(&self) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        match (
            std::fs::symlink_metadata(&self.socket),
            std::fs::metadata(&self.dir),
        ) {
            (Ok(socket), Ok(dir)) => socket.uid() == dir.uid(),
            _ => false,
        }
    }
}

fn build() -> String {
    format!("{:032x}", crate::cache::namespace("daemon", &[]))
}

pub(crate) fn disabled() -> bool {
    std::env::var_os("RASP_NO_DAEMON").is_some_and(|value| !value.is_empty() && value != "0")
}

fn env_duration(name: &str, unit: fn(u64) -> Duration, default: Duration) -> Duration {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .map_or(default, unit)
}

fn run_timeout() -> Duration {
    env_duration("RASP_DAEMON_TIMEOUT_MS", Duration::from_millis, RUN_TIMEOUT)
}

fn idle_timeout() -> Duration {
    env_duration("RASP_DAEMON_IDLE_SECS", Duration::from_secs, IDLE_TIMEOUT)
}

fn exchange(paths: &Paths, message: &Message, timeout: Duration) -> Result<Reply> {
    #[cfg(unix)]
    if !paths.socket_is_ours() {
        bail!("no daemon socket");
    }
    let name = paths.name()?;
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    let (sender, receiver) = std::sync::mpsc::channel();
    drop(std::thread::spawn(move || {
        drop(sender.send(talk(name, &line, timeout)));
    }));
    receiver
        .recv_timeout(timeout)
        .map_err(|_| anyhow!("the daemon did not answer within {timeout:?}"))?
}

fn talk(name: Name<'static>, line: &[u8], timeout: Duration) -> Result<Reply> {
    let stream = ConnectOptions::new()
        .name(name)
        .wait_mode(ConnectWaitMode::Timeout(timeout))
        .connect_sync()?;
    drop(stream.set_recv_timeout(Some(timeout)));
    drop(stream.set_send_timeout(Some(timeout)));
    (&stream).write_all(line)?;
    (&stream).flush()?;
    let mut answer = String::new();
    _ = BufReader::new(&stream).read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

fn ping(paths: &Paths, timeout: Duration) -> Option<Status> {
    match exchange(paths, &Message::Ping, timeout) {
        Ok(Reply::Status(status)) => Some(status),
        _ => None,
    }
}

pub(crate) fn remote(
    root: &Path,
    start: &Path,
    config: Option<&Path>,
    tool: Tool,
    request: &Request<'_>,
) -> Result<Option<Outcome>> {
    if disabled() || crate::cache::disabled() {
        return Ok(None);
    }
    let Ok(paths) = Paths::of(root) else {
        return Ok(None);
    };
    if !paths.running() {
        return Ok(None);
    }
    let timeout = run_timeout();
    if ping(&paths, PING_TIMEOUT).is_none_or(|status| status.build != build()) {
        return Ok(None);
    }
    let message = Message::Run {
        build: build(),
        job: Job {
            tool,
            config: config.map(|path| start.join(path)),
            start: start.to_path_buf(),
            paths: request.paths.clone(),
            only: request
                .only
                .as_ref()
                .map(|only| only.iter().cloned().collect()),
            fix: request.fix,
            rules: request.rule_filter.clone(),
        },
    };
    match exchange(&paths, &message, timeout) {
        Ok(Reply::Done(outcome)) => Ok(Some(*outcome)),
        Err(error) if request.fix => Err(error.context(
            "the daemon may still be applying these fixes, so rasp did not fix the files again; \
             check them and rerun, or run `rasp daemon stop` first",
        )),
        _ => Ok(None),
    }
}

fn stop_at(paths: &Paths) -> bool {
    let stopping = matches!(
        exchange(paths, &Message::Stop, PING_TIMEOUT),
        Ok(Reply::Stopping)
    );
    let deadline = Instant::now() + STOP_TIMEOUT;
    while paths.running() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    stopping
}

pub(crate) fn stop_for_clean(root: &Path, all: bool) {
    if all {
        if let Some(base) = crate::cache::base_dir(root) {
            for dir in crate::cache::repo_dirs(&base) {
                let paths = Paths::new(dir);
                if paths.running() {
                    _ = stop_at(&paths);
                }
            }
        }
    } else if let Ok(paths) = Paths::of(root)
        && paths.running()
    {
        _ = stop_at(&paths);
    }
}

pub(crate) fn command(command: DaemonCommand) -> Result<ExitCode> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    let loaded = crate::config::load(&cwd, None)?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let paths = Paths::of(&root)?;
    let mut out = std::io::stdout().lock();
    match command {
        DaemonCommand::Serve => serve(&root, &paths).map(|()| ExitCode::SUCCESS),
        DaemonCommand::Start => {
            if let Some(status) = ping(&paths, PING_TIMEOUT) {
                if status.build == build() {
                    writeln!(out, "daemon already running, pid {}", status.pid)?;
                    return Ok(ExitCode::SUCCESS);
                }
                _ = stop_at(&paths);
            }
            let pid = start(&root, &paths)?;
            writeln!(out, "daemon started, pid {pid}")?;
            Ok(ExitCode::SUCCESS)
        }
        DaemonCommand::Stop => {
            if stop_at(&paths) {
                writeln!(out, "daemon stopped")?;
            } else {
                writeln!(out, "no daemon running")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        DaemonCommand::Status { json } => {
            let status = ping(&paths, PING_TIMEOUT);
            if json {
                serde_json::to_writer_pretty(
                    &mut out,
                    &serde_json::json!({
                        "running": status.is_some(),
                        "daemon": status,
                        "socket": paths.socket,
                        "log": paths.log,
                    }),
                )?;
                writeln!(out)?;
            } else if let Some(status) = &status {
                writeln!(
                    out,
                    "running, pid {}, up {}s, {} requests, watching {}{}",
                    status.pid,
                    status.uptime_secs,
                    status.requests,
                    if status.watching { "on" } else { "off" },
                    if status.build == build() {
                        ""
                    } else {
                        ", built from another rasp binary so clients run locally"
                    }
                )?;
            } else {
                writeln!(out, "not running")?;
            }
            Ok(if status.is_some() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
    }
}

fn start(root: &Path, paths: &Paths) -> Result<u32> {
    let mut child = spawn(root, paths)?;
    let deadline = Instant::now() + START_TIMEOUT;
    let mut exited = false;
    while Instant::now() < deadline {
        if let Some(status) = ping(paths, PING_TIMEOUT)
            && status.build == build()
        {
            return Ok(status.pid);
        }
        if !exited && let Some(code) = child.try_wait()? {
            if !code.success() {
                bail!(
                    "the daemon exited with {code} before it answered:\n{}",
                    log_tail(&paths.log)
                );
            }
            exited = true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!(
        "the daemon did not answer within {} seconds, see {}",
        START_TIMEOUT.as_secs(),
        paths.log.display()
    );
}

fn log_tail(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines
        .get(lines.len().saturating_sub(20)..)
        .unwrap_or_default()
        .join("\n")
}

fn spawn(root: &Path, paths: &Paths) -> Result<std::process::Child> {
    let exe = std::env::current_exe().context("cannot find the rasp binary")?;
    std::fs::create_dir_all(&paths.dir)
        .with_context(|| format!("cannot create {}", paths.dir.display()))?;
    let log = File::options()
        .create(true)
        .append(true)
        .open(&paths.log)
        .with_context(|| format!("cannot open {}", paths.log.display()))?;
    let mut command = std::process::Command::new(exe);
    _ = command
        .args(["daemon", "serve"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        _ = command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        _ = command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command.spawn().context("cannot start the daemon")
}

#[derive(Debug)]
struct Shared {
    root: PathBuf,
    paths: Paths,
    started: Instant,
    last_request: Mutex<Instant>,
    requests: AtomicU64,
    watching: AtomicBool,
    changed: Mutex<HashSet<PathBuf>>,
    last: Mutex<Option<Job>>,
    run: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn take_lock(paths: &Paths) -> Result<Option<File>> {
    std::fs::create_dir_all(&paths.dir)
        .with_context(|| format!("cannot create {}", paths.dir.display()))?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&paths.lock)
        .with_context(|| format!("cannot open {}", paths.lock.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).with_context(|| format!("cannot lock {}", paths.lock.display()))
        }
    }
}

fn listener(paths: &Paths) -> Result<interprocess::local_socket::Listener> {
    #[cfg(unix)]
    if std::fs::symlink_metadata(&paths.socket).is_ok() {
        if !paths.socket_is_ours() {
            bail!("{} belongs to another user", paths.socket.display());
        }
        std::fs::remove_file(&paths.socket)
            .with_context(|| format!("cannot remove {}", paths.socket.display()))?;
    }
    let options = ListenerOptions::new().name(paths.name()?);
    #[cfg(target_os = "linux")]
    let options = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt as _;
        options.mode(0o600)
    };
    #[cfg(windows)]
    let options = {
        use interprocess::os::windows::local_socket::ListenerOptionsExt as _;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        options.security_descriptor(SecurityDescriptor::deserialize(widestring::u16cstr!(
            "D:P(A;;GA;;;OW)(A;;GA;;;SY)"
        ))?)
    };
    options
        .create_sync()
        .context("cannot listen on the daemon socket")
}

fn serve(root: &Path, paths: &Paths) -> Result<()> {
    let Some(held) = take_lock(paths)? else {
        return Ok(());
    };
    drop(
        File::options()
            .write(true)
            .open(&paths.log)
            .and_then(|log| log.set_len(0)),
    );
    crate::cache::keep_resident();
    let listener = listener(paths)?;
    let shared = Arc::new(Shared {
        root: root.to_path_buf(),
        paths: paths.clone(),
        started: Instant::now(),
        last_request: Mutex::new(Instant::now()),
        requests: AtomicU64::new(0),
        watching: AtomicBool::new(false),
        changed: Mutex::new(HashSet::new()),
        last: Mutex::new(None),
        run: Mutex::new(()),
    });
    shared.watching.store(watch(&shared), Ordering::Relaxed);
    {
        let shared = Arc::clone(&shared);
        drop(std::thread::spawn(move || tick(&shared)));
    }
    for connection in listener.incoming() {
        let Ok(stream) = connection else { continue };
        let shared = Arc::clone(&shared);
        drop(std::thread::spawn(move || handle(&shared, &stream)));
    }
    drop(held);
    Ok(())
}

fn gone(paths: &Paths) -> bool {
    !paths.lock.exists() || (cfg!(unix) && std::fs::symlink_metadata(&paths.socket).is_err())
}

fn save(shared: &Shared) {
    if gone(&shared.paths) {
        return;
    }
    for cache in crate::cache::resident_caches() {
        drop(cache.save());
    }
}

#[expect(
    clippy::exit,
    reason = "the daemon ends here while the listener thread is blocked in accept"
)]
fn shutdown(shared: &Shared, keep: bool) -> ! {
    let _guard = lock(&shared.run);
    if keep {
        save(shared);
    }
    #[cfg(unix)]
    drop(std::fs::remove_file(&shared.paths.socket));
    std::process::exit(0)
}

fn tick(shared: &Shared) -> ! {
    let idle = idle_timeout();
    let mut saved = Instant::now();
    loop {
        std::thread::sleep(TICK);
        if gone(&shared.paths) {
            shutdown(shared, false);
        }
        if lock(&shared.last_request).elapsed() >= idle {
            shutdown(shared, true);
        }
        if saved.elapsed() >= SAVE_EVERY {
            save(shared);
            saved = Instant::now();
        }
        let changed = std::mem::take(&mut *lock(&shared.changed));
        let Some(last) = lock(&shared.last).clone() else {
            continue;
        };
        let files: Vec<PathBuf> = changed.into_iter().filter(|path| path.is_file()).collect();
        if files.is_empty() {
            continue;
        }
        drop(run(
            shared,
            Job {
                paths: files.clone(),
                only: Some(files),
                fix: false,
                ..last
            },
            None,
        ));
    }
}

fn handle(shared: &Shared, stream: &Stream) {
    drop(stream.set_recv_timeout(Some(REQUEST_TIMEOUT)));
    let mut line = String::new();
    if BufReader::new(stream).read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    drop(stream.set_recv_timeout(None));
    drop(stream.set_send_timeout(Some(REQUEST_TIMEOUT)));
    let message = serde_json::from_str::<Message>(&line);
    let stopping = matches!(message, Ok(Message::Stop));
    let reply = match message {
        Ok(Message::Ping) => Reply::Status(Status {
            pid: std::process::id(),
            root: shared.root.clone(),
            build: build(),
            uptime_secs: shared.started.elapsed().as_secs(),
            requests: shared.requests.load(Ordering::Relaxed),
            watching: shared.watching.load(Ordering::Relaxed),
        }),
        Ok(Message::Stop) => Reply::Stopping,
        Ok(Message::Run { build: wanted, job }) => {
            if wanted == build() {
                *lock(&shared.last_request) = Instant::now();
                _ = shared.requests.fetch_add(1, Ordering::Relaxed);
                *lock(&shared.last) = Some(job.clone());
                match run(shared, job, Some(stream)) {
                    Ok(outcome) => Reply::Done(Box::new(outcome)),
                    Err(error) => Reply::Failed {
                        message: format!("{error:#}"),
                    },
                }
            } else {
                Reply::Failed {
                    message: "daemon runs another rasp build".to_owned(),
                }
            }
        }
        Err(error) => Reply::Failed {
            message: error.to_string(),
        },
    };
    if let Ok(mut bytes) = serde_json::to_vec(&reply) {
        bytes.push(b'\n');
        drop((&*stream).write_all(&bytes));
        drop((&*stream).flush());
    }
    if stopping {
        shutdown(shared, true);
    }
}

fn run(shared: &Shared, job: Job, client: Option<&Stream>) -> Result<Outcome> {
    let _guard = lock(&shared.run);
    if job.fix && client.is_some_and(left) {
        bail!("the client left before its fix run started");
    }
    let loaded = crate::config::load(&job.start, job.config.as_deref())?;
    if loaded.root.canonicalize().unwrap_or(loaded.root) != shared.root {
        bail!("this request belongs to another project root");
    }
    let request = Request {
        root: &shared.root,
        config: &loaded.config,
        paths: job.paths,
        only: job.only.map(|only| only.into_iter().collect()),
        fix: job.fix,
        rule_filter: job.rules,
    };
    match job.tool {
        Tool::Check => crate::engine::run(&request, &|_| {}),
        Tool::Spell => crate::spell::run(&request, &|_| {}),
    }
}

fn left(stream: &Stream) -> bool {
    use std::io::Read as _;
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0_u8; 1];
    let left = match (&*stream).read(&mut byte) {
        Ok(read) => read == 0,
        Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
    };
    drop(stream.set_nonblocking(false));
    left
}

fn watch(shared: &Arc<Shared>) -> bool {
    use notify::Watcher as _;
    let (sender, receiver) = crossbeam_channel::unbounded::<notify::Result<notify::Event>>();
    let Ok(mut watcher) = notify::recommended_watcher(move |event| drop(sender.send(event))) else {
        return false;
    };
    let dirs: Vec<PathBuf> = crate::engine::walk(std::slice::from_ref(&shared.root), true)
        .into_iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| entry.path)
        .chain(std::iter::once(shared.root.clone()))
        .collect();
    for dir in &dirs {
        if watcher
            .watch(dir, notify::RecursiveMode::NonRecursive)
            .is_err()
        {
            return false;
        }
    }
    let watcher = Arc::new(Mutex::new(watcher));
    let handle = Arc::clone(&watcher);
    let shared = Arc::clone(shared);
    drop(std::thread::spawn(move || {
        for event in receiver {
            let Ok(event) = event else { continue };
            if !changes_files(event.kind) {
                continue;
            }
            let created = matches!(event.kind, notify::EventKind::Create(_));
            let mut found = Vec::new();
            for path in event.paths {
                if path.components().any(|c| c.as_os_str() == ".git") {
                    continue;
                }
                if created && path.is_dir() {
                    found.extend(watch_new_dir(&handle, &path));
                } else {
                    found.push(path);
                }
            }
            lock(&shared.changed).extend(found);
        }
    }));
    true
}

const fn changes_files(kind: notify::EventKind) -> bool {
    use notify::EventKind;
    use notify::event::ModifyKind;
    matches!(
        kind,
        EventKind::Any
            | EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(
                ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Name(_) | ModifyKind::Other
            )
    )
}

fn watch_new_dir(watcher: &Mutex<notify::RecommendedWatcher>, dir: &Path) -> Vec<PathBuf> {
    use notify::Watcher as _;
    let (dirs, files): (Vec<_>, Vec<_>) = crate::engine::walk(&[dir.to_path_buf()], true)
        .into_iter()
        .partition(|entry| entry.is_dir);
    let mut guard = lock(watcher);
    drop(guard.watch(dir, notify::RecursiveMode::NonRecursive));
    for entry in &dirs {
        drop(guard.watch(&entry.path, notify::RecursiveMode::NonRecursive));
    }
    drop(guard);
    files.into_iter().map(|entry| entry.path).collect()
}
