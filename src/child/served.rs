use std::collections::BTreeMap;
use std::io::{BufReader, ErrorKind};
use std::process::{ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::{GRACE, Limits, MEMORY_EVERY, MIB, Reason, Stopped, memory_only, pause};
use crate::process_tree::ProcessTree;

type Tree = Arc<Mutex<ProcessTree>>;

pub(crate) struct Served {
    tool: &'static str,
    pid: u32,
    tree: Tree,
    requests: Option<ChildStdin>,
    replies: BufReader<ChildStdout>,
    killed: bool,
    profile: Profile,
}

struct Watched {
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

const TIME_TO_START: Duration = Duration::from_secs(60);
const ROOM_TO_START: u64 = 1024;

impl Limits {
    pub(crate) const fn to_start() -> Self {
        Self {
            time: Some(TIME_TO_START),
            memory: None,
        }
    }

    pub(crate) fn enough_to_start(self) -> Self {
        Self {
            time: self.time.map(|time| time.max(TIME_TO_START)),
            memory: self.memory.map(|memory| memory.max(ROOM_TO_START)),
        }
    }

    pub(crate) fn is_short(self) -> bool {
        self.time.is_some_and(|time| time < Duration::from_secs(10))
    }
}

static WATCHED: Mutex<BTreeMap<u32, Watched>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

fn watched() -> MutexGuard<'static, BTreeMap<u32, Watched>> {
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
        Ok(Self {
            tool,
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
        if !keep_watch() {
            return Ok(Err(std::io::Error::other(
                "rasp could not watch its limits",
            )));
        }
        let mut all = watched();
        let idle = all.is_empty();
        drop(all.insert(
            self.pid,
            Watched {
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
        let talked = talk(requests, &mut self.replies);
        let stopped = watched().remove(&self.pid).and_then(|asked| asked.stopped);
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

    pub(crate) fn deadline() -> Instant {
        Instant::now() + GRACE
    }

    pub(crate) fn dismiss(&mut self) {
        drop(self.requests.take());
    }

    pub(crate) fn end(self) -> std::io::Result<ExitStatus> {
        self.end_by(Self::deadline())
    }

    pub(crate) fn end_by(mut self, deadline: Instant) -> std::io::Result<ExitStatus> {
        self.dismiss();
        let mut tree = lock(&self.tree);
        let asked = Instant::now();
        let ended = loop {
            match tree.try_wait() {
                Ok(None) if Instant::now() < deadline => thread::sleep(pause(asked.elapsed())),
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
            Profile::remove(&self.profile);
        }
        ended
    }
}

fn keep_watch() -> bool {
    static WATCHING: OnceLock<bool> = OnceLock::new();
    *WATCHING.get_or_init(|| {
        thread::Builder::new()
            .name("rasp-limits".to_owned())
            .spawn(|| watch())
            .is_ok()
    })
}

fn watch() -> ! {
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
        let long: Vec<sysinfo::Pid> = all
            .iter()
            .filter(|(_, asked)| asked.stopped.is_none() && asked.limits.memory.is_some())
            .filter(|(_, asked)| asked.since.elapsed() >= MEMORY_EVERY)
            .map(|(pid, _)| sysinfo::Pid::from_u32(*pid))
            .collect();
        drop(all);
        stop_the_large(&long);
        thread::sleep(left);
    }
}

fn stop_the_large(long: &[sysinfo::Pid]) {
    if long.is_empty() {
        return;
    }
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(long),
        true,
        memory_only(),
    );
    let mut all = watched();
    for pid in long {
        let used = system.process(*pid).map_or(0, sysinfo::Process::memory);
        if let Some(asked) = all.get_mut(&pid.as_u32())
            && let Some(limit) = asked.limits.memory
            && used > limit.saturating_mul(MIB)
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

    const fn remove(_: &Self) {}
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
    use std::process::Command;
    use std::time::Duration;

    use super::{Limits, ROOM_TO_START, Served, TIME_TO_START};

    fn served(program: &str, argument: &str) -> std::io::Result<Served> {
        Served::start(Command::new(program).arg(argument), "test")
    }

    #[test]
    fn a_question_that_needs_the_start_gets_at_least_its_limits() {
        let enough = |time, memory| {
            let limits = Limits { time, memory }.enough_to_start();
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
    fn a_process_ends_by_itself_and_those_that_hang_share_one_deadline() {
        let ended = served("cat", "-").unwrap().end().unwrap();
        assert!(ended.success(), "{ended}");
        let all: Vec<Served> = (0..4).map(|_| served("sleep", "60").unwrap()).collect();
        let deadline = Served::deadline();
        for process in all {
            let ended = process.end_by(deadline).unwrap();
            assert!(ended.to_string().contains("signal: 9"), "{ended}");
        }
        assert!(deadline.elapsed() < Duration::from_secs(4));
    }
}
