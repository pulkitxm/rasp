use std::fs::File;
use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::Builder;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use notify::Watcher as _;
use serde_json::value::RawValue;

use super::place::{self, Place};
use super::wire::{self, Ask, Job, Reply, Shadow, Status};
use super::world::{self, Behind, Refusal, World};

const MAX_ANSWERS: usize = 8;
const MAX_CHANGED: usize = 1_000;
const RENEW_ABOVE: usize = 32;
const QUIET: Duration = Duration::from_millis(150);
const LONGEST_WAIT: Duration = Duration::from_secs(2);
const REST: u32 = 4;
const MOST_REST: u32 = 5;
const TICK: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_mins(30);
const FORGET: Duration = Duration::from_mins(15);
const MOST_DAEMONS: usize = 4;
const RETRY: Duration = Duration::from_mins(1);
const SLOW: &str = "comparing the files takes longer than a command waits";
const OTHER_CONFIG: &str = "the settings are not the ones of the project folder";
const OUTSIDE: &str = "a folder it checks is ignored";
const READS_MORE: &str = "a rule reads files that are not watched";
const FAILED: &str = "the run in the background failed or printed a warning";
const REQUEST: Duration = Duration::from_secs(5);
const SHADOW: Duration = Duration::from_mins(5);
const REFUSED: Duration = Duration::from_mins(5);
const REFUSED_REST: u32 = 20;
const MAX_ANSWER: u64 = 32 << 20;
const LARGE: &str = "it finds so many problems that a run in full is as fast";
const NESTED: &str = "a folder below the project has a config of its own";
const MOVING: &str = "the project keeps changing";

enum Event {
    Want(Box<Job>),
    Moved,
    Quit,
}

struct Base {
    version: u64,
    members: Vec<u64>,
    outcome: Box<RawValue>,
    left_out: Vec<PathBuf>,
    behind: Behind,
}

impl Base {
    fn holds(&self, index: usize) -> bool {
        self.members
            .get(index >> 6)
            .is_some_and(|word| word >> (index & 63) & 1 == 1)
    }
}

enum Kept {
    Wanted,
    Answer(Base),
    Failed(u64, Instant),
    Large(Instant),
    Nested(Instant),
    OtherConfig,
    Outside,
    ReadsMore,
}

struct Known {
    job: Job,
    used: Instant,
    kept: Kept,
}

struct State {
    world: Option<World>,
    refused: Option<String>,
    refused_until: Option<Instant>,
    version: u64,
    swept: Option<Instant>,
    pace: Duration,
    slow: bool,
    overdue: bool,
    known: Vec<Known>,
    asked: Instant,
    served: u64,
    missed: u64,
    watching: bool,
}

impl State {
    fn sweep(&mut self, since: Instant) -> bool {
        if self.world.is_some() && self.swept.is_some_and(|swept| swept >= since) {
            return true;
        }
        let begun = Instant::now();
        let Some(world) = &mut self.world else {
            return false;
        };
        if world.sweep() {
            self.version = world.version();
            self.swept = Some(begun);
            self.pace = begun.elapsed();
            return true;
        }
        self.forget_world();
        false
    }

    fn forget_world(&mut self) {
        if let Some(world) = self.world.take() {
            self.version = world.version();
        }
        self.swept = None;
        for known in &mut self.known {
            known.kept = Kept::Wanted;
        }
    }

    fn want(&mut self, job: Job) {
        let now = Instant::now();
        if let Some(known) = self.known.iter_mut().find(|known| known.job == job) {
            known.used = now;
            let again = match known.kept {
                Kept::OtherConfig => true,
                Kept::Failed(_, when) => when.elapsed() >= RETRY,
                Kept::Large(when) | Kept::Nested(when) => when.elapsed() >= REFUSED,
                Kept::Wanted | Kept::Answer(_) | Kept::Outside | Kept::ReadsMore => false,
            };
            if again {
                known.kept = Kept::Wanted;
            }
            return;
        }
        if self.known.len() >= MAX_ANSWERS
            && let Some(oldest) = self
                .known
                .iter()
                .enumerate()
                .min_by_key(|(_, known)| known.used)
                .map(|(index, _)| index)
        {
            drop(self.known.swap_remove(oldest));
        }
        self.known.push(Known {
            job,
            used: now,
            kept: Kept::Wanted,
        });
    }
}

fn idle() -> Duration {
    super::setting("RASP_DAEMON_IDLE_SECS")
        .ok()
        .flatten()
        .map_or(IDLE, Duration::from_secs)
}

struct Burst {
    first: Instant,
    last: Instant,
}

impl Burst {
    fn due(&self) -> Instant {
        (self.last + QUIET).min(self.first + LONGEST_WAIT)
    }
}

struct Server {
    top: PathBuf,
    identity: (u64, u64),
    place: Place,
    socket: (u64, u64),
    started: Instant,
    state: Mutex<State>,
    events: Mutex<Sender<Event>>,
    signalled: AtomicBool,
    stopping: AtomicBool,
}

impl Server {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, event: Event) {
        drop(
            self.events
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(event),
        );
    }

    fn answer(&self, stream: &UnixStream) -> Result<()> {
        let arrived = Instant::now();
        stream.set_write_timeout(Some(REQUEST))?;
        match wire::receive(stream, REQUEST)? {
            Ask::Status => wire::send(stream, &Reply::<()>::Status(self.status())),
            Ask::Stop => {
                self.stopping.store(true, Ordering::SeqCst);
                self.tell(Event::Quit);
                wire::send(stream, &Reply::<()>::Stopping)
            }
            Ask::Check { job, top, patience } => {
                let line = self.check(&job, top, arrived, patience)?;
                let missed = line.is_none();
                match line {
                    Some(line) => std::io::Write::write_all(&mut &*stream, &line)?,
                    None => wire::send(stream, &Reply::<()>::Miss)?,
                }
                if missed {
                    drop(stream.set_read_timeout(None));
                    drop((&mut &*stream).read(&mut [0]));
                    self.tell(Event::Want(Box::new(job)));
                }
                Ok(())
            }
        }
    }

    fn check(
        &self,
        job: &Job,
        top: (u64, u64),
        arrived: Instant,
        patience: Duration,
    ) -> Result<Option<Vec<u8>>> {
        let mut state = self.state();
        state.asked = arrived;
        state.slow = state.pace >= patience;
        let found = if top == self.identity && !state.slow {
            Self::found(&mut state, job, arrived)?
        } else {
            None
        };
        if found.is_some() {
            state.served += 1;
        } else {
            state.missed += 1;
        }
        let overdue = std::mem::take(&mut state.overdue);
        drop(state);
        if overdue {
            self.tell(Event::Moved);
        }
        Ok(found)
    }

    fn found(state: &mut State, job: &Job, arrived: Instant) -> Result<Option<Vec<u8>>> {
        let held = |known: &Known| known.job == *job && matches!(known.kept, Kept::Answer(_));
        if !state.known.iter().any(held) || !state.sweep(arrived) {
            return Ok(None);
        }
        let State {
            world,
            known,
            overdue,
            ..
        } = state;
        let (Some(world), Some(known)) = (world, known.iter_mut().find(|known| held(known))) else {
            return Ok(None);
        };
        let Kept::Answer(base) = &mut known.kept else {
            return Ok(None);
        };
        known.used = arrived;
        let changed: Vec<PathBuf> = world
            .touched_since(base.version)
            .filter(|index| base.holds(*index))
            .take(MAX_CHANGED + 1)
            .filter_map(|index| world.path(index))
            .collect();
        if changed.len() > RENEW_ABOVE {
            *overdue = true;
        }
        if changed.len() > MAX_CHANGED {
            return Ok(None);
        }
        let reply = Reply::Known {
            outcome: &base.outcome,
            changed,
            left_out: base.left_out.clone(),
            behind: base.behind.files(),
        };
        let mut line = serde_json::to_vec(&reply)?;
        line.push(b'\n');
        Ok(Some(line))
    }

    fn status(&self) -> Status {
        let state = self.state();
        Status {
            pid: std::process::id(),
            project: self.top.clone(),
            uptime_seconds: self.started.elapsed().as_secs(),
            files: state.world.as_ref().map_or(0, World::len),
            answers: state
                .known
                .iter()
                .filter(|known| matches!(known.kept, Kept::Answer(_)))
                .count(),
            served: state.served,
            missed: state.missed,
            watching: state.watching,
            refused: state.refused.clone().or_else(|| {
                if state.slow {
                    return Some(SLOW.to_owned());
                }
                state.known.iter().find_map(|known| match known.kept {
                    Kept::OtherConfig => Some(OTHER_CONFIG.to_owned()),
                    Kept::Outside => Some(OUTSIDE.to_owned()),
                    Kept::ReadsMore => Some(READS_MORE.to_owned()),
                    Kept::Failed(..) => Some(FAILED.to_owned()),
                    Kept::Large(_) => Some(LARGE.to_owned()),
                    Kept::Nested(_) => Some(NESTED.to_owned()),
                    Kept::Wanted | Kept::Answer(_) => None,
                })
            }),
        }
    }

    fn outdated(&self) -> bool {
        place::installed_build() != place::build()
            || world::identity(&self.top) != Some(self.identity)
            || !self.top.join(".git").exists()
            || world::identity(&self.place.socket) != Some(self.socket)
            || self.state().asked.elapsed() >= idle()
    }

    fn keep_warm(self: &Arc<Self>, events: &Receiver<Event>) {
        let mut watcher = None;
        let mut rest_until = Instant::now();
        let mut burst: Option<Burst> = None;
        let mut urgent = false;
        let mut stale = false;
        let mut again = 0;
        while !self.stopping.load(Ordering::SeqCst) {
            let now = Instant::now();
            let due = match &burst {
                _ if urgent => now,
                Some(burst) => burst.due().max(rest_until),
                None => now + TICK.min(idle()),
            };
            if due > now {
                match events.recv_timeout(due - now) {
                    Ok(Event::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                    Ok(Event::Want(job)) => {
                        self.state().want(*job);
                        urgent = true;
                    }
                    Ok(Event::Moved) => {
                        self.signalled.store(false, Ordering::SeqCst);
                        let now = Instant::now();
                        burst
                            .get_or_insert(Burst {
                                first: now,
                                last: now,
                            })
                            .last = now;
                    }
                    Err(RecvTimeoutError::Timeout) if burst.is_none() => {
                        if self.outdated() {
                            return;
                        }
                        if stale {
                            stale = false;
                            burst = self.renew(&mut watcher, 0);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
                continue;
            }
            urgent = false;
            stale = true;
            burst = self.renew(&mut watcher, RENEW_ABOVE);
            again = if burst.is_some() { again + 1 } else { 0 };
            rest_until = Instant::now() + now.elapsed() * (REST << again.min(MOST_REST));
            if self.outdated() {
                return;
            }
        }
    }

    fn renew(
        self: &Arc<Self>,
        watcher: &mut Option<notify::RecommendedWatcher>,
        most_changed: usize,
    ) -> Option<Burst> {
        let first = Instant::now();
        self.refresh(watcher, most_changed).then(|| Burst {
            first,
            last: Instant::now(),
        })
    }

    fn refresh(
        self: &Arc<Self>,
        watcher: &mut Option<notify::RecommendedWatcher>,
        most_changed: usize,
    ) -> bool {
        let mut state = self.state();
        if !state.sweep(Instant::now()) {
            if state
                .refused_until
                .is_some_and(|until| Instant::now() < until)
            {
                return false;
            }
            let version = state.version + 1;
            drop(state);
            let begun = Instant::now();
            let built = World::build(&self.top, Path::new(""), version);
            state = self.state();
            match built {
                Ok(world) => {
                    *watcher = self.watch(&world);
                    state.watching = watcher.is_some();
                    state.refused = None;
                    state.refused_until = None;
                    state.version = world.version();
                    state.world = Some(world);
                }
                Err(refusal) => {
                    *watcher = None;
                    state.watching = false;
                    state.version = version;
                    let Refusal::Never(reason) = refusal else {
                        state.refused = Some(MOVING.to_owned());
                        return true;
                    };
                    state.refused = Some(reason);
                    state.refused_until = Some(
                        Instant::now() + (begun.elapsed() * REFUSED_REST).clamp(TICK / 15, REFUSED),
                    );
                    return false;
                }
            }
        }
        state.known.retain(|known| known.used.elapsed() < FORGET);
        let State { world, known, .. } = &*state;
        let Some(world) = world else {
            return true;
        };
        let version = world.version();
        let jobs: Vec<Job> = known
            .iter()
            .filter(|known| match &known.kept {
                Kept::Wanted => true,
                Kept::OtherConfig
                | Kept::Outside
                | Kept::ReadsMore
                | Kept::Large(_)
                | Kept::Nested(_) => false,
                Kept::Failed(version, _) => world.touched_since(*version).next().is_some(),
                Kept::Answer(base) => {
                    world
                        .touched_since(base.version)
                        .filter(|index| base.holds(*index))
                        .take(most_changed + 1)
                        .count()
                        > most_changed
                }
            })
            .map(|known| known.job.clone())
            .collect();
        if !jobs.is_empty()
            && let Some(world) = &mut state.world
        {
            world.listen_above();
        }
        drop(state);
        for job in jobs {
            if self.stopping.load(Ordering::SeqCst) {
                return false;
            }
            if !self.keep(&job, self.shadow(&job), version) {
                return true;
            }
        }
        false
    }

    fn keep(&self, job: &Job, shadow: Result<Shadow<Box<RawValue>>>, version: u64) -> bool {
        let mut state = self.state();
        if !state.sweep(Instant::now()) {
            return false;
        }
        if state
            .world
            .as_mut()
            .is_some_and(|world| world.moved_since(version) || !world.was_quiet_above())
        {
            return false;
        }
        let State { world, known, .. } = &mut *state;
        let kept = match (shadow, world) {
            (Ok(shadow), _) if shadow.key != job.key => Kept::OtherConfig,
            (Ok(shadow), _) if shadow.large => Kept::Large(Instant::now()),
            (Ok(shadow), _) if shadow.nested => Kept::Nested(Instant::now()),
            (Ok(shadow), _) if shadow.reads_more => Kept::ReadsMore,
            (Ok(shadow), Some(world)) => {
                base(shadow, world, version).map_or(Kept::Outside, Kept::Answer)
            }
            _ => Kept::Failed(version, Instant::now()),
        };
        if let Some(known) = known.iter_mut().find(|known| known.job == *job) {
            known.kept = kept;
        }
        drop(state);
        true
    }

    fn shadow(&self, job: &Job) -> Result<Shadow<Box<RawValue>>> {
        let mut child = crate::child::rasp()?
            .args(["daemon", "shadow"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let output = std::thread::scope(|scope| {
            let noise = Builder::new().spawn_scoped(scope, move || read(stderr));
            let answer = Builder::new().spawn_scoped(scope, move || read(stdout));
            let (Ok(noise), Ok(answer)) = (noise, answer) else {
                drop(child.kill());
                drop(child.wait());
                return None;
            };
            drop(stdin.map(|stdin| serde_json::to_writer(stdin, job)));
            let begun = Instant::now();
            while !answer.is_finished()
                && begun.elapsed() < SHADOW
                && !self.stopping.load(Ordering::SeqCst)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            if !answer.is_finished() {
                drop(child.kill());
            }
            Some((child.wait(), answer.join(), noise.join()))
        });
        let Some((Ok(status), Ok(answer), Ok(noise))) = output else {
            bail!("the shadow run failed");
        };
        if !status.success() || !noise.is_empty() {
            bail!("the shadow run failed or warned");
        }
        let answer: Shadow<Box<RawValue>> = serde_json::from_slice(&answer)?;
        if answer.build != place::build() {
            bail!("the shadow ran another build");
        }
        Ok(answer)
    }

    fn watch(self: &Arc<Self>, world: &World) -> Option<notify::RecommendedWatcher> {
        let server = Arc::clone(self);
        if world.dirs().count() > watches() {
            return None;
        }
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if !event.is_ok_and(|event| event.kind.is_access())
                    && !server.signalled.swap(true, Ordering::SeqCst)
                {
                    server.tell(Event::Moved);
                }
            })
            .ok()?;
        if cfg!(target_os = "macos") {
            watcher
                .watch(&self.top, notify::RecursiveMode::Recursive)
                .ok()?;
            return Some(watcher);
        }
        let folders = world.dirs().map(notify::PathOp::watch_non_recursive);
        watcher.update_paths(folders.collect()).ok()?;
        Some(watcher)
    }
}

fn base(shadow: Shadow<Box<RawValue>>, world: &World, version: u64) -> Option<Base> {
    if !shadow.dirs.iter().all(|dir| world.has_dir(dir)) {
        return None;
    }
    let mut members = vec![0_u64; world.len().div_ceil(64)];
    for file in &shadow.files {
        let index = world.file(file)?;
        *members.get_mut(index >> 6)? |= 1 << (index & 63);
    }
    Some(Base {
        version,
        members,
        outcome: shadow.outcome,
        left_out: shadow.left_out,
        behind: Behind::read(shadow.unseen),
    })
}

fn watches() -> usize {
    std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
        .ok()
        .and_then(|most| most.trim().parse::<usize>().ok())
        .map_or(usize::MAX, |most| most >> 4)
}

fn read(pipe: Option<impl Read>) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(pipe) = pipe {
        drop(pipe.take(MAX_ANSWER).read_to_end(&mut bytes));
    }
    bytes
}

pub(super) fn serve() -> Result<ExitCode> {
    close_inherited();
    _ = nix::unistd::setsid();
    let first: Option<Job> = serde_json::from_reader(std::io::stdin().lock()).ok();
    let top = std::env::current_dir()?.canonicalize()?;
    let (Some(place), Some(identity)) = (Place::of(&top), world::identity(&top)) else {
        bail!("no private folder for the daemon socket");
    };
    if !dependable(&top) {
        bail!("the project is on a file system without dependable times");
    }
    let lock = File::create(&place.lock)?;
    if lock.try_lock().is_err() || !place::same(&place.lock, &lock) {
        return Ok(ExitCode::SUCCESS);
    }
    if place.sweep(&top) >= MOST_DAEMONS {
        drop(std::fs::remove_file(&place.lock));
        bail!("other daemons run for this project");
    }
    drop(std::fs::remove_file(&place.socket));
    let listener = UnixListener::bind(&place.socket)?;
    let Some(socket) = world::identity(&place.socket) else {
        bail!("the daemon socket is gone");
    };
    let (sender, events) = channel();
    let now = Instant::now();
    let server = Arc::new(Server {
        top,
        identity,
        place,
        socket,
        started: now,
        state: Mutex::new(State {
            world: None,
            refused: None,
            version: 0,
            refused_until: None,
            swept: None,
            pace: Duration::ZERO,
            slow: false,
            overdue: false,
            known: Vec::new(),
            asked: now,
            served: 0,
            missed: 0,
            watching: false,
        }),
        events: Mutex::new(sender),
        signalled: AtomicBool::new(false),
        stopping: AtomicBool::new(false),
    });
    if let Some(job) = first {
        server.tell(Event::Want(Box::new(job)));
    }
    let answering = Builder::new().spawn({
        let server = Arc::clone(&server);
        move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    std::thread::sleep(QUIET);
                    continue;
                };
                let server = Arc::clone(&server);
                drop(Builder::new().spawn(move || drop(server.answer(&stream))));
            }
        }
    });
    if answering.is_ok() {
        server.keep_warm(&events);
    }
    if world::identity(&server.place.socket) == Some(server.socket) {
        drop(std::fs::remove_file(&server.place.socket));
        drop(std::fs::remove_file(&server.place.lock));
    }
    drop(lock);
    drop(answering.context("cannot start the thread that answers")?);
    Ok(ExitCode::SUCCESS)
}

fn close_inherited() {
    let open: Vec<i32> = std::fs::read_dir("/dev/fd")
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in open {
        _ = nix::unistd::close(fd);
    }
}

#[cfg(target_os = "linux")]
fn dependable(top: &Path) -> bool {
    const BCACHEFS: &str = "ca451a4e";
    const BTRFS: &str = "9123683e";
    const EXT: &str = "ef53";
    const F2FS: &str = "f2f52010";
    const OVERLAY: &str = "794c7630";
    const XFS: &str = "58465342";
    const ZFS: &str = "2fc12fc1";
    nix::sys::statfs::statfs(top).is_ok_and(|stats| {
        let kind = format!("{:x}", stats.filesystem_type().0);
        [BCACHEFS, BTRFS, EXT, F2FS, OVERLAY, XFS, ZFS].contains(&kind.as_str())
    })
}

#[cfg(not(target_os = "linux"))]
fn dependable(top: &Path) -> bool {
    nix::sys::statfs::statfs(top)
        .is_ok_and(|stats| ["apfs", "hfs", "ufs", "zfs"].contains(&stats.filesystem_type_name()))
}

#[cfg(test)]
mod tests;
