use std::collections::HashSet;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ListenerOptions, Name, Stream};
use serde::{Deserialize, Serialize};

use crate::engine::{Outcome, Request};

#[derive(Debug, Subcommand)]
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
    Ping {
        build: String,
    },
    Stop,
    Run {
        build: String,
        tool: Tool,
        start: PathBuf,
        config: Option<PathBuf>,
        paths: Vec<PathBuf>,
        only: Option<Vec<PathBuf>>,
        fix: bool,
        rules: Vec<String>,
    },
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

fn build() -> String {
    format!("{:032x}", crate::cache::namespace("daemon", &[]))
}

pub(crate) fn disabled() -> bool {
    std::env::var_os("RASP_NO_DAEMON").is_some_and(|value| !value.is_empty() && value != "0")
}

fn socket_path(root: &Path) -> Option<PathBuf> {
    crate::cache::repo_dir(root).map(|dir| dir.join("daemon.sock"))
}

fn name(root: &Path) -> Result<Name<'static>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
        let _ = socket_path;
        Ok(format!("rasp-{}", crate::cache::repo_key(root)).to_ns_name::<GenericNamespaced>()?)
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::{GenericFilePath, ToFsName as _};
        let path = socket_path(root).context("cannot find the user cache directory")?;
        Ok(path.to_fs_name::<GenericFilePath>()?.into_owned())
    }
}

fn exchange(root: &Path, message: &Message) -> Result<Reply> {
    let stream = Stream::connect(name(root)?)?;
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    (&stream).write_all(&line)?;
    (&stream).flush()?;
    let mut reader = BufReader::new(&stream);
    let mut answer = String::new();
    _ = reader.read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

pub(crate) fn remote(root: &Path, config: Option<&Path>, tool: Tool, request: &Request<'_>) -> Option<Outcome> {
    if disabled() || crate::cache::disabled() {
        return None;
    }
    #[cfg(not(windows))]
    if !socket_path(root).is_some_and(|path| path.exists()) {
        return None;
    }
    let start = std::env::current_dir().ok()?.canonicalize().ok()?;
    let message = Message::Run {
        build: build(),
        tool,
        config: config.map(|path| start.join(path)),
        start,
        paths: request.paths.clone(),
        only: request
            .only
            .as_ref()
            .map(|only| only.iter().cloned().collect()),
        fix: request.fix,
        rules: request.rule_filter.clone(),
    };
    match exchange(root, &message) {
        Ok(Reply::Done(outcome)) => Some(*outcome),
        _ => None,
    }
}

pub(crate) fn command(command: DaemonCommand) -> Result<ExitCode> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    let loaded = crate::config::load(&cwd, None)?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let mut out = std::io::stdout().lock();
    match command {
        DaemonCommand::Serve => serve(&root).map(|()| ExitCode::SUCCESS),
        DaemonCommand::Start => {
            if let Ok(Reply::Status(status)) = exchange(&root, &Message::Ping { build: build() }) {
                if status.build == build() {
                    writeln!(out, "daemon already running, pid {}", status.pid)?;
                    return Ok(ExitCode::SUCCESS);
                }
                _ = exchange(&root, &Message::Stop);
                std::thread::sleep(Duration::from_millis(200));
            }
            let pid = spawn(&root)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if let Ok(Reply::Status(status)) = exchange(&root, &Message::Ping { build: build() }) {
                    writeln!(out, "daemon started, pid {}", status.pid)?;
                    return Ok(ExitCode::SUCCESS);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            bail!("daemon (pid {pid}) did not answer within 10 seconds");
        }
        DaemonCommand::Stop => {
            if matches!(exchange(&root, &Message::Stop), Ok(Reply::Stopping)) {
                writeln!(out, "daemon stopped")?;
            } else {
                writeln!(out, "no daemon running")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        DaemonCommand::Status { json } => {
            let status = match exchange(&root, &Message::Ping { build: build() }) {
                Ok(Reply::Status(status)) => Some(status),
                _ => None,
            };
            if json {
                serde_json::to_writer_pretty(&mut out, &serde_json::json!({ "running": status.is_some(), "daemon": status }))?;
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

fn spawn(root: &Path) -> Result<u32> {
    let exe = std::env::current_exe().context("cannot find the rasp binary")?;
    let mut command = std::process::Command::new(exe);
    _ = command
        .args(["daemon", "serve"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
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
    let child = command.spawn().context("cannot start the daemon")?;
    Ok(child.id())
}

#[derive(Debug, Clone)]
struct Last {
    tool: Tool,
    start: PathBuf,
    config: Option<PathBuf>,
    rules: Vec<String>,
}

#[derive(Debug)]
struct Shared {
    root: PathBuf,
    started: Instant,
    requests: AtomicU64,
    watching: AtomicBool,
    changed: Mutex<HashSet<PathBuf>>,
    last: Mutex<Option<Last>>,
    run: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn serve(root: &Path) -> Result<()> {
    crate::cache::keep_resident();
    #[cfg(not(windows))]
    if let Some(path) = socket_path(root) {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
    }
    let listener = ListenerOptions::new()
        .name(name(root)?)
        .reclaim_name(true)
        .create_sync()
        .context("cannot listen on the daemon socket")?;
    let shared = Arc::new(Shared {
        root: root.to_path_buf(),
        started: Instant::now(),
        requests: AtomicU64::new(0),
        watching: AtomicBool::new(false),
        changed: Mutex::new(HashSet::new()),
        last: Mutex::new(None),
        run: Mutex::new(()),
    });
    shared.watching.store(watch(&shared), Ordering::Relaxed);
    let warmer = {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || warm(&shared))
    };
    for connection in listener.incoming() {
        let Ok(stream) = connection else { continue };
        if handle(&shared, &stream) {
            break;
        }
    }
    drop(warmer);
    for cache in crate::cache::resident_caches() {
        drop(cache.save());
    }
    #[cfg(not(windows))]
    if let Some(path) = socket_path(root) {
        drop(std::fs::remove_file(path));
    }
    Ok(())
}

fn warm(shared: &Shared) {
    let mut idle = 0_u32;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let changed: Vec<PathBuf> = lock(&shared.changed).drain().collect();
        idle += 1;
        if idle >= 20 {
            idle = 0;
            for cache in crate::cache::resident_caches() {
                drop(cache.save());
            }
        }
        let Some(last) = lock(&shared.last).clone() else {
            continue;
        };
        let files: Vec<PathBuf> = changed.into_iter().filter(|path| path.is_file()).collect();
        if files.is_empty() {
            continue;
        }
        drop(run(
            shared,
            last.tool,
            &last.start,
            last.config.as_deref(),
            files.clone(),
            Some(files),
            false,
            last.rules,
        ));
    }
}

fn handle(shared: &Shared, stream: &Stream) -> bool {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return false;
    }
    let reply = match serde_json::from_str::<Message>(&line) {
        Ok(Message::Ping { .. }) => Reply::Status(Status {
            pid: std::process::id(),
            root: shared.root.clone(),
            build: build(),
            uptime_secs: shared.started.elapsed().as_secs(),
            requests: shared.requests.load(Ordering::Relaxed),
            watching: shared.watching.load(Ordering::Relaxed),
        }),
        Ok(Message::Stop) => Reply::Stopping,
        Ok(Message::Run {
            build: wanted,
            tool,
            start,
            config,
            paths,
            only,
            fix,
            rules,
        }) => {
            if wanted == build() {
                _ = shared.requests.fetch_add(1, Ordering::Relaxed);
                *lock(&shared.last) = Some(Last {
                    tool,
                    start: start.clone(),
                    config: config.clone(),
                    rules: rules.clone(),
                });
                match run(shared, tool, &start, config.as_deref(), paths, only, fix, rules) {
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
    let stopping = matches!(reply, Reply::Stopping);
    if let Ok(mut bytes) = serde_json::to_vec(&reply) {
        bytes.push(b'\n');
        drop((&*stream).write_all(&bytes));
        drop((&*stream).flush());
    }
    stopping
}

fn run(
    shared: &Shared,
    tool: Tool,
    start: &Path,
    config: Option<&Path>,
    paths: Vec<PathBuf>,
    only: Option<Vec<PathBuf>>,
    fix: bool,
    rules: Vec<String>,
) -> Result<Outcome> {
    let _guard = lock(&shared.run);
    let loaded = crate::config::load(start, config)?;
    if loaded.root.canonicalize().unwrap_or(loaded.root) != shared.root {
        bail!("this request belongs to another project root");
    }
    let request = Request {
        root: &shared.root,
        config: &loaded.config,
        paths,
        only: only.map(|only| only.into_iter().collect()),
        fix,
        rule_filter: rules,
    };
    match tool {
        Tool::Check => crate::engine::run(&request, &|_| {}),
        Tool::Spell => crate::spell::run(&request, &|_| {}),
    }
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
        if watcher.watch(dir, notify::RecursiveMode::NonRecursive).is_err() {
            return false;
        }
    }
    let watcher = Arc::new(Mutex::new(watcher));
    let handle = Arc::clone(&watcher);
    let shared = Arc::clone(shared);
    _ = std::thread::spawn(move || {
        for event in receiver {
            let Ok(event) = event else { continue };
            let mut found = Vec::new();
            for path in event.paths {
                if path.components().any(|c| c.as_os_str() == ".git") {
                    continue;
                }
                if matches!(event.kind, notify::EventKind::Create(_)) && path.is_dir() {
                    let fresh = crate::engine::walk(std::slice::from_ref(&path), true);
                    let mut guard = lock(&handle);
                    drop(guard.watch(&path, notify::RecursiveMode::NonRecursive));
                    for entry in fresh {
                        if entry.is_dir {
                            drop(guard.watch(&entry.path, notify::RecursiveMode::NonRecursive));
                        } else {
                            found.push(entry.path);
                        }
                    }
                    continue;
                }
                found.push(path);
            }
            lock(&shared.changed).extend(found);
        }
    });
    true
}
