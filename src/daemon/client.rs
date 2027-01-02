use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread::Builder;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::Stopped;
use super::place::{self, Place};
use super::wire::{self, Ask, Job, Line, Reply, Status};
use super::world;
use crate::cache::ResultCache;
use crate::config::Home;
use crate::engine::{self, LOCKFILE_CONFLICT, Outcome, Request};

const PATIENCE: Duration = Duration::from_millis(250);
const WORTH_KEEPING: Duration = Duration::from_millis(60);
const STOPPING: Duration = Duration::from_secs(5);

pub(crate) fn check(request: &Request<'_>, progress: &(dyn Fn(usize) + Sync)) -> Result<Outcome> {
    let started = Instant::now();
    let Some((top, place)) = daemon_for(request) else {
        return engine::run(request, progress);
    };
    let settings = Settings::read()?;
    let line = wire::connect(&place.socket);
    let running = !matches!(line, Line::Dead);
    let waiting = if let Line::Open(stream) = line {
        if let Ok(reply) = ask(request, top, &stream, settings.patience)
            && let Some(mut outcome) = finish(request, reply)?
        {
            outcome.duration = started.elapsed();
            return Ok(outcome);
        }
        Some(stream)
    } else {
        None
    };
    let outcome = engine::run(request, progress)?;
    drop(waiting);
    if !running && settings.is_worth_keeping(outcome.duration) {
        drop(start(top, request));
    }
    Ok(outcome)
}

struct Settings {
    after: Option<Duration>,
    patience: Duration,
}

impl Settings {
    fn read() -> Result<Self> {
        _ = super::setting("RASP_DAEMON_IDLE_SECS")?;
        Ok(Self {
            after: super::setting("RASP_DAEMON_AFTER_MS")?.map(Duration::from_millis),
            patience: super::setting("RASP_DAEMON_WAIT_MS")?
                .filter(|wait| *wait > 0)
                .map_or(PATIENCE, Duration::from_millis),
        })
    }

    fn is_worth_keeping(&self, duration: Duration) -> bool {
        self.after.map_or_else(
            || duration >= WORTH_KEEPING && !crate::style::in_ci(),
            |after| duration >= after,
        )
    }
}

fn daemon_for<'a>(request: &Request<'a>) -> Option<(&'a Path, Place)> {
    if request.fix
        || !request.tree.home(request.root).is_ok_and(|home| {
            home.config.daemon.enabled && !names_an_excluded_project(request, &home)
        })
        || crate::variables::is_on("RASP_NO_DAEMON")
        || crate::cache::disabled()
        || crate::config::stand_in().is_some()
        || request.paths.iter().any(|path| path != request.root)
        || request.only.is_some()
    {
        return None;
    }
    let top = place::top(request.root)?;
    Some((top, Place::of(top)?))
}

fn names_an_excluded_project(request: &Request<'_>, home: &Home) -> bool {
    !request.paths.is_empty() && home.excludes_folder(request.root)
}

fn ask(
    request: &Request<'_>,
    top: &Path,
    stream: &UnixStream,
    patience: Duration,
) -> Result<Reply<Outcome>> {
    stream.set_write_timeout(Some(patience))?;
    let Some(identity) = world::identity(top) else {
        bail!("the project folder is gone");
    };
    let ask = Ask::Check {
        job: Job::of(request)?,
        top: identity,
        patience,
    };
    wire::send(stream, &ask)?;
    wire::receive(stream, patience)
}

const INHERITED: [&str; 9] = [
    "HOME",
    "LLVM_PROFILE_FILE",
    "PATH",
    "RASP_CACHE_DIR",
    "RASP_CACHE_MAX_SIZE",
    "RASP_DAEMON_IDLE_SECS",
    "RAYON_NUM_THREADS",
    "TMPDIR",
    "XDG_CACHE_HOME",
];

fn finish(request: &Request<'_>, reply: Reply<Outcome>) -> Result<Option<Outcome>> {
    let check = |files: &[PathBuf], behind: Vec<PathBuf>| -> Result<Outcome> {
        rasp_write::start_workers(None)?;
        let groups = request.tree.groups(files.to_vec())?;
        let behind = engine::behind_ignores(request, behind)?;
        let mut scopes = engine::scopes(request, &groups, "check", &ResultCache::off())?;
        scopes.extend(engine::scopes_for_secrets(
            request,
            &behind,
            &ResultCache::off(),
        )?);
        Ok(engine::check_scopes(request, &scopes, &|_| {}))
    };
    Ok(match reply {
        Reply::Known {
            mut outcome,
            changed,
            left_out,
            behind,
        } => {
            for folder in &left_out {
                crate::left_out::add(folder);
            }
            if !changed.is_empty() || !behind.is_empty() {
                let names: std::collections::HashSet<String> = changed
                    .iter()
                    .map(|path| engine::relative(request.root, path))
                    .collect();
                outcome
                    .diagnostics
                    .retain(|d| d.rule == LOCKFILE_CONFLICT || !names.contains(d.path.as_str()));
                let skipped_before = outcome.skipped.len();
                outcome.skipped.retain(|file| !names.contains(&file.path));
                let kept = outcome.files_checked + skipped_before - outcome.skipped.len();
                let fresh = check(&changed, behind)?;
                outcome.files_checked = kept.saturating_sub(changed.len()) + fresh.files_checked;
                outcome.skipped.extend(fresh.skipped);
                outcome.skipped.sort();
                outcome.failed.extend(fresh.failed);
                outcome.diagnostics.extend(
                    fresh
                        .diagnostics
                        .into_iter()
                        .filter(|d| d.rule != LOCKFILE_CONFLICT),
                );
                outcome.diagnostics.sort();
            }
            Some(outcome)
        }
        Reply::Miss | Reply::Status(_) | Reply::Stopping => None,
    })
}

fn start(top: &Path, request: &Request<'_>) -> Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    _ = command.env_clear().envs(
        INHERITED
            .iter()
            .filter_map(|name| Some((name, std::env::var_os(name)?))),
    );
    let mut child = command
        .args(["daemon", "serve"])
        .current_dir(top)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        serde_json::to_writer(&mut stdin, &Job::of(request)?)?;
        stdin.flush()?;
    }
    drop(Builder::new().spawn(move || child.wait()));
    Ok(())
}

fn query<T>(
    socket: &Path,
    message: &Ask,
    read: impl FnOnce(Reply<Outcome>) -> Option<T>,
) -> Option<T> {
    let Line::Open(stream) = wire::connect(socket) else {
        return None;
    };
    stream.set_write_timeout(Some(STOPPING)).ok()?;
    wire::send(&stream, message).ok()?;
    read(wire::receive(&stream, STOPPING).ok()?)
}

pub(crate) fn stop(root: &Path) -> Stopped {
    let mut sockets = place::top(root).map_or_else(Default::default, Place::every);
    sockets.retain(|socket| !matches!(wire::connect(socket), Line::Dead));
    if sockets.is_empty() {
        return Stopped::NoneRan;
    }
    let deadline = Instant::now() + STOPPING;
    std::thread::scope(|scope| {
        for socket in &sockets {
            let ask = || query(socket, &Ask::Stop, |_| Some(()));
            if Builder::new().spawn_scoped(scope, ask).is_err() {
                _ = ask();
            }
        }
    });
    while sockets.iter().any(|socket| socket.exists()) {
        if Instant::now() >= deadline {
            return Stopped::StillRuns;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Stopped::Ended
}

pub(super) fn status(json: bool) -> Result<ExitCode> {
    let root = std::env::current_dir()?.canonicalize()?;
    let status: Option<Status> = place::top(&root).and_then(Place::of).and_then(|place| {
        query(&place.socket, &Ask::Status, |reply| match reply {
            Reply::Status(status) => Some(status),
            _ => None,
        })
    });
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(
            &mut out,
            &serde_json::json!({ "running": status.is_some(), "daemon": status }),
        )?;
        writeln!(out)?;
    } else if let Some(status) = &status {
        writeln!(
            out,
            "running for {}, pid {}",
            status.project.display(),
            status.pid
        )?;
        writeln!(
            out,
            "{} watched, {} kept, {} served from memory, {} run in full",
            crate::style::plural(status.files, "file"),
            crate::style::plural(status.answers, "answer"),
            status.served,
            status.missed
        )?;
        if let Some(reason) = &status.refused {
            writeln!(out, "some commands run in full: {reason}")?;
        }
    } else {
        writeln!(out, "not running")?;
    }
    drop(out);
    if !json {
        crate::footer::say("Asked the daemon");
    }
    Ok(if status.is_some() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
