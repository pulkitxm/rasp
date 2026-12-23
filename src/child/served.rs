use std::collections::BTreeMap;
use std::io::{BufReader, ErrorKind};
use std::process::{ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Instant;

use super::{
    GRACE, Limits, MEMORY_EVERY, MIB, RUNNING, Reason, Running, SLOTS, Stopped, memory_only, pause,
    record, release,
};
use crate::process_tree::ProcessTree;

type Tree = Arc<Mutex<ProcessTree>>;

pub(crate) struct Served {
    tool: &'static str,
    slot: u64,
    pid: u32,
    tree: Tree,
    requests: Option<ChildStdin>,
    replies: BufReader<ChildStdout>,
    killed: bool,
    profile: Profile,
}

struct Watched {
    tool: &'static str,
    pid: u32,
    tree: Tree,
    limits: Limits,
    since: Instant,
    stopped: Option<Reason>,
}

impl Watched {
    fn stop(&mut self, reason: Reason) {
        self.stopped = Some(reason);
        lock(&self.tree).kill();
    }
}

static WATCHED: Mutex<BTreeMap<u64, Watched>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

fn watched() -> MutexGuard<'static, BTreeMap<u64, Watched>> {
    WATCHED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lock(tree: &Tree) -> MutexGuard<'_, ProcessTree> {
    tree.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Served {
    pub(crate) fn start(command: &mut Command, tool: &'static str) -> std::io::Result<Self> {
        let profile = Profile::of(command);
        _ = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut tree = crate::tools::managed::spawn(command)?;
        let pipes = tree.take_stdin().zip(tree.take_stdout());
        let Some((requests, replies)) = pipes else {
            tree.kill();
            return Err(ErrorKind::BrokenPipe.into());
        };
        let slot = SLOTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let running = Running {
            pid: None,
            tool: tool.to_owned(),
            filter: false,
            rss: 0,
        };
        drop(
            RUNNING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(slot, running),
        );
        Ok(Self {
            tool,
            slot,
            pid: tree.id(),
            tree: Arc::new(Mutex::new(tree)),
            requests: Some(requests),
            replies: BufReader::new(replies),
            killed: false,
            profile,
        })
    }

    pub(crate) fn ask<T>(
        &mut self,
        limits: Limits,
        talk: impl FnOnce(&mut ChildStdin, &mut BufReader<ChildStdout>) -> std::io::Result<T>,
    ) -> Result<std::io::Result<T>, Stopped> {
        let Some(requests) = self.requests.as_mut() else {
            return Ok(Err(ErrorKind::BrokenPipe.into()));
        };
        let watching = keep_watch();
        if watching {
            let mut all = watched();
            let idle = all.is_empty();
            drop(all.insert(
                self.slot,
                Watched {
                    tool: self.tool,
                    pid: self.pid,
                    tree: Arc::clone(&self.tree),
                    limits,
                    since: Instant::now(),
                    stopped: None,
                },
            ));
            drop(all);
            if idle {
                ASKED.notify_one();
            }
        }
        let talked = talk(requests, &mut self.replies);
        let stopped = watched().remove(&self.slot).and_then(|asked| asked.stopped);
        match stopped {
            Some(reason) => {
                self.killed = true;
                Err(Stopped {
                    tool: self.tool.to_owned(),
                    reason,
                })
            }
            None => Ok(talked),
        }
    }

    pub(crate) fn dismiss(&mut self) {
        drop(self.requests.take());
    }

    pub(crate) fn end(mut self) -> std::io::Result<ExitStatus> {
        self.dismiss();
        let mut tree = lock(&self.tree);
        let asked = Instant::now();
        let ended = loop {
            match tree.try_wait() {
                Ok(None) if asked.elapsed() < GRACE => thread::sleep(pause(asked.elapsed())),
                Ok(None) => {
                    tree.kill();
                    self.killed = true;
                    break tree.wait();
                }
                Ok(Some(status)) => break Ok(status),
                Err(error) => break Err(error),
            }
        };
        drop(tree);
        if self.killed {
            self.profile.remove();
        }
        release(self.slot);
        ended
    }
}

fn keep_watch() -> bool {
    static WATCHING: OnceLock<bool> = OnceLock::new();
    *WATCHING.get_or_init(|| {
        thread::Builder::new()
            .name("rasp-limits".to_owned())
            .spawn(watch)
            .is_ok()
    })
}

fn watch() {
    loop {
        let mut all = watched();
        while all.is_empty() {
            all = ASKED.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
        let mut left = MEMORY_EVERY;
        for asked in all.values_mut().filter(|asked| asked.stopped.is_none()) {
            if let Some(limit) = asked.limits.time {
                match limit.checked_sub(asked.since.elapsed()) {
                    Some(rest) if !rest.is_zero() => left = left.min(rest),
                    _ => asked.stop(Reason::Time(limit)),
                }
            }
        }
        let long: Vec<(u64, u32)> = all
            .iter()
            .filter(|(_, asked)| asked.stopped.is_none())
            .filter(|(_, asked)| asked.since.elapsed() >= MEMORY_EVERY)
            .map(|(slot, asked)| (*slot, asked.pid))
            .collect();
        drop(all);
        stop_the_large(&long);
        thread::sleep(left);
    }
}

fn stop_the_large(long: &[(u64, u32)]) {
    if long.is_empty() {
        return;
    }
    let pids: Vec<sysinfo::Pid> = long
        .iter()
        .map(|(_, pid)| sysinfo::Pid::from_u32(*pid))
        .collect();
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&pids),
        true,
        memory_only(),
    );
    let mut all = watched();
    for ((slot, _), pid) in long.iter().zip(pids) {
        let rss = system.process(pid).map_or(0, sysinfo::Process::memory);
        let Some(asked) = all.get_mut(slot) else {
            continue;
        };
        record(*slot, asked.tool, rss);
        if let Some(limit) = asked
            .limits
            .memory
            .filter(|limit| rss > limit.saturating_mul(MIB))
        {
            asked.stop(Reason::Memory(limit));
        }
    }
    drop(all);
}

#[cfg(not(coverage))]
struct Profile;

#[cfg(not(coverage))]
impl Profile {
    const fn of(_: &mut Command) -> Self {
        Self
    }

    const fn remove(&self) {}
}

#[cfg(coverage)]
struct Profile(Option<(std::path::PathBuf, String)>);

#[cfg(coverage)]
impl Profile {
    fn of(command: &mut Command) -> Self {
        static HELPERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self((|| {
            let pattern = std::path::PathBuf::from(std::env::var_os("LLVM_PROFILE_FILE")?);
            let name = pattern.file_name()?.to_str()?;
            let kept = name.split('%').next()?.trim_end_matches(".profraw");
            let number = HELPERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let own = format!("{kept}{}-helper{number}-", std::process::id());
            let folder = pattern.parent()?.to_path_buf();
            let file = folder.join(format!("{own}%p-%m.profraw"));
            _ = command.env("LLVM_PROFILE_FILE", file);
            Some((folder, own))
        })())
    }

    fn remove(&self) {
        let Some((folder, own)) = &self.0 else {
            return;
        };
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(own) {
                drop(std::fs::remove_file(entry.path()));
            }
        }
    }
}
