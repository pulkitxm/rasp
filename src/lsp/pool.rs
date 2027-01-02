use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Read, Write as _};
use std::process::Stdio;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, TryRecvError, after, bounded, never, select, unbounded};

use super::worker::{Job, Kind, Source};
use crate::child::Patience;
use crate::process_tree::ProcessTree;

const LIMIT: Duration = Duration::from_secs(30);
const EXTERNAL_LIMIT: Duration = Duration::from_mins(5);
const CLOSING: Duration = Duration::from_secs(3);
const GLANCE: Duration = Duration::from_millis(100);
const LAST_WORDS: Duration = Duration::from_secs(1);
const MOST_EXTERNAL: usize = 2;
const REFILL_AFTER: Duration = Duration::from_millis(40);
const LONGEST_PAUSE: Duration = Duration::from_mins(1);

#[derive(Debug)]
pub(super) struct Cancel(#[expect(dead_code, reason = "dropping it cancels the run")] Sender<()>);

#[derive(Debug)]
pub(super) struct Output {
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: String,
    pub(super) code: Option<i32>,
}

#[derive(Debug)]
pub(super) enum Ended {
    Finished(Output),
    TimedOut,
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone)]
pub(super) enum Work {
    Worker(Kind),
    Format(Box<Job>, Option<OsString>),
}

type Digest<R> = Box<dyn FnOnce(Ended) -> R + Send>;

struct Order<R> {
    work: Work,
    input: Result<Vec<u8>, String>,
    external: bool,
    waits_for_others: bool,
    urgent: bool,
    digest: Digest<R>,
    cancelled: Receiver<()>,
}

pub(super) struct Pool<R> {
    orders: Sender<Order<R>>,
    attendant: JoinHandle<()>,
}

impl<R> fmt::Debug for Pool<R> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Pool").finish_non_exhaustive()
    }
}

impl<R: Send + 'static> Pool<R> {
    pub(super) fn new(done: Sender<R>) -> io::Result<Self> {
        let (orders, waiting) = unbounded();
        let attendant = thread::Builder::new()
            .spawn(move || attend(&waiting, done))
            .map_err(|error| refused(&error))?;
        Ok(Self { orders, attendant })
    }

    pub(super) fn close(self) {
        drop(self.orders);
        drop(self.attendant.join());
    }

    pub(super) fn analyze(
        &self,
        kind: Kind,
        job: &Job,
        urgent: bool,
        digest: impl FnOnce(Ended) -> R + Send + 'static,
    ) -> Cancel {
        let (cancel, cancelled) = bounded(0);
        drop(self.orders.send(Order {
            work: Work::Worker(kind),
            input: serde_json::to_vec(job).map_err(|error| error.to_string()),
            external: job.source == Source::Disk,
            waits_for_others: job.source == Source::Disk,
            urgent,
            digest: Box::new(digest),
            cancelled,
        }));
        Cancel(cancel)
    }

    pub(super) fn format(
        &self,
        mut job: Job,
        range: Option<OsString>,
        is_slow: bool,
        digest: impl FnOnce(Ended) -> R + Send + 'static,
    ) -> Cancel {
        let (cancel, cancelled) = bounded(0);
        let text = std::mem::take(&mut job.text);
        drop(self.orders.send(Order {
            work: Work::Format(Box::new(job), range),
            input: Ok(text.into_bytes()),
            external: false,
            waits_for_others: is_slow,
            urgent: true,
            digest: Box::new(digest),
            cancelled,
        }));
        Cancel(cancel)
    }
}

struct Desk<R> {
    done: Sender<R>,
    freed: Sender<bool>,
    queue: VecDeque<Order<R>>,
    spares: BTreeMap<Kind, ProcessTree>,
    running: usize,
    running_external: usize,
    most: usize,
    pause: Duration,
}

fn refused(error: &io::Error) -> io::Error {
    io::Error::other(format!("cannot start a thread that checks files: {error}"))
}

const KINDS: [Kind; 3] = [Kind::Check, Kind::Lint, Kind::Spell];

fn attend<R: Send + 'static>(orders: &Receiver<Order<R>>, done: Sender<R>) {
    let (freed, returned) = unbounded();
    let mut desk = Desk {
        done,
        freed,
        queue: VecDeque::new(),
        spares: BTreeMap::new(),
        running: 0,
        running_external: 0,
        most: thread::available_parallelism()
            .map_or(KINDS.len(), |cores| cores.get().max(KINDS.len())),
        pause: REFILL_AFTER,
    };
    loop {
        let refill = if desk.running == desk.running_external && desk.missing().is_some() {
            after(desk.pause)
        } else {
            never()
        };
        select! {
            recv(orders) -> order => match order {
                Ok(order) if order.urgent => desk.queue.push_front(order),
                Ok(order) => desk.queue.push_back(order),
                Err(_) => break,
            },
            recv(returned) -> external => {
                desk.running -= 1;
                desk.running_external -= usize::from(external.unwrap_or_default());
            }
            recv(refill) -> _ => desk.refill(),
        }
        desk.serve();
    }
    for spare in desk.spares.values_mut() {
        spare.kill();
    }
    let patience = after(CLOSING);
    while desk.running > 0 {
        select! {
            recv(returned) -> _ => desk.running -= 1,
            recv(patience) -> _ => return,
        }
    }
}

impl<R: Send + 'static> Desk<R> {
    fn missing(&self) -> Option<Kind> {
        KINDS
            .into_iter()
            .find(|kind| !self.spares.contains_key(kind))
    }

    fn refill(&mut self) {
        let Some(kind) = self.missing() else {
            return;
        };
        if let Ok(spare) = start(&Work::Worker(kind)) {
            drop(self.spares.insert(kind, spare));
            self.pause = REFILL_AFTER;
        } else {
            self.pause = (self.pause * 2).min(LONGEST_PAUSE);
        }
    }

    fn serve(&mut self) {
        while self.running < self.most {
            let Some(order) = self
                .queue
                .iter()
                .position(|order| !order.external || self.running_external < MOST_EXTERNAL)
                .and_then(|at| self.queue.remove(at))
            else {
                return;
            };
            self.take(order);
        }
    }

    fn take(&mut self, mut order: Order<R>) {
        let gone = order.cancelled.try_recv();
        if gone.is_err_and(|error| error == TryRecvError::Disconnected) {
            drop(self.done.send((order.digest)(Ended::Cancelled)));
            return;
        }
        let input = match std::mem::replace(&mut order.input, Ok(Vec::new())) {
            Ok(input) => input,
            Err(reason) => {
                drop(self.done.send((order.digest)(Ended::Failed(reason))));
                return;
            }
        };
        let spare = match &order.work {
            Work::Worker(kind) => self.spares.remove(kind).and_then(alive),
            Work::Format(..) => None,
        };
        let child = spare.map_or_else(|| start(&order.work), Ok);
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                let ended = Ended::Failed(format!("cannot start rasp: {error}"));
                drop(self.done.send((order.digest)(ended)));
                return;
            }
        };
        self.pause = REFILL_AFTER;
        let done = self.done.clone();
        let freed = self.freed.clone();
        let (give, given) = bounded::<(ProcessTree, Order<R>)>(1);
        let work = move || {
            let Ok((child, order)) = given.recv() else {
                return;
            };
            let patience = Patience::new(limit(order.waits_for_others), order.waits_for_others);
            let ended = follow(child, input, patience, &order.cancelled);
            drop(done.send((order.digest)(ended)));
            _ = freed.send(order.external);
        };
        if let Err(error) = thread::Builder::new().spawn(work) {
            child.kill();
            let ended = Ended::Failed(refused(&error).to_string());
            drop(self.done.send((order.digest)(ended)));
            return;
        }
        self.running += 1;
        self.running_external += usize::from(order.external);
        drop(give.send((child, order)));
    }
}

fn alive(mut child: ProcessTree) -> Option<ProcessTree> {
    matches!(child.try_wait(), Ok(None)).then_some(child)
}

fn start(work: &Work) -> io::Result<ProcessTree> {
    let mut command = crate::child::rasp()?;
    match work {
        Work::Worker(kind) => {
            _ = command.args(["lsp", "--worker", kind.name()]);
        }
        Work::Format(job, rest) => {
            _ = command
                .args(["lsp", "--format"])
                .arg(&job.file)
                .arg("--folder")
                .arg(&job.folder)
                .args(job.inside.then_some("--inside"))
                .arg("--")
                .args(rest)
                .current_dir(&job.folder);
        }
    }
    ProcessTree::spawn(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
}

const fn limit(waits_for_others: bool) -> Duration {
    if waits_for_others {
        EXTERNAL_LIMIT
    } else {
        LIMIT
    }
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> io::Result<Receiver<Vec<u8>>> {
    let (send, receive) = bounded(1);
    let work = move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut bytes));
        }
        drop(send.send(bytes));
    };
    drop(thread::Builder::new().spawn(work)?);
    Ok(receive)
}

type Heard = (Receiver<Vec<u8>>, Receiver<Vec<u8>>);

fn talk(child: &mut ProcessTree, input: Vec<u8>) -> io::Result<Heard> {
    let stdin = child.take_stdin();
    let stdout = drain(child.take_stdout())?;
    let stderr = drain(child.take_stderr())?;
    let work = move || {
        if let Some(mut stdin) = stdin {
            drop(stdin.write_all(&input));
        }
    };
    drop(thread::Builder::new().spawn(work)?);
    Ok((stdout, stderr))
}

fn follow(
    mut child: ProcessTree,
    input: Vec<u8>,
    mut patience: Patience,
    cancelled: &Receiver<()>,
) -> Ended {
    let (stdout, stderr) = match talk(&mut child, input) {
        Ok(heard) => heard,
        Err(error) => {
            child.kill();
            return Ended::Failed(refused(&error).to_string());
        }
    };
    let stopped = |mut child: ProcessTree| {
        drop(crate::child::end(&mut child));
        child.kill();
    };
    let mut leaving: Option<Instant> = None;
    let stdout = loop {
        select! {
            recv(stdout) -> bytes => break bytes.unwrap_or_default(),
            recv(cancelled) -> _ => {
                stopped(child);
                return Ended::Cancelled;
            }
            recv(after(GLANCE)) -> _ => match leaving {
                Some(since) if since.elapsed() > LAST_WORDS => child.kill(),
                None if matches!(child.try_wait(), Ok(Some(_))) => leaving = Some(Instant::now()),
                None if patience.is_over(&child) => {
                    stopped(child);
                    return Ended::TimedOut;
                }
                _ => {}
            },
        }
    };
    match child.wait() {
        Ok(status) => Ended::Finished(Output {
            stdout,
            stderr: String::from_utf8_lossy(&stderr.recv_timeout(LAST_WORDS).unwrap_or_default())
                .into_owned(),
            code: status.code(),
        }),
        Err(error) => Ended::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use crossbeam_channel::bounded;

    use super::{Ended, Patience, follow};
    use crate::process_tree::ProcessTree;

    const PART: &str = "RASP_TEST_EDITOR_PART";
    const LIMIT: Duration = Duration::from_secs(2);

    fn work(time: Duration) {
        let started = Instant::now();
        while started.elapsed() < time {
            std::hint::spin_loop();
        }
    }

    #[test]
    fn a_part_of_the_tests_below() {
        let Some(part) = std::env::var_os(PART) else {
            return;
        };
        if part == "works on four threads" {
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    drop(scope.spawn(|| work(LIMIT / 2)));
                }
            });
            return;
        }
        let started = Instant::now();
        while started.elapsed() < LIMIT * 3 {
            if part == "works" {
                work(Duration::from_millis(15));
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }

    fn followed(part: &str, waits_for_others: bool) -> Ended {
        let mut command = Command::new(std::env::current_exe().unwrap());
        let child = ProcessTree::spawn(
            command
                .args(["--exact", "lsp::pool::tests::a_part_of_the_tests_below"])
                .env(PART, part)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        let (_cancel, cancelled) = bounded(0);
        let patience = Patience::new(LIMIT, waits_for_others);
        follow(child.unwrap(), Vec::new(), patience, &cancelled)
    }

    #[test]
    fn a_process_that_works_is_not_too_long_for_the_editor() {
        for part in ["works", "works on four threads"] {
            let ended = followed(part, false);
            assert!(
                matches!(&ended, Ended::Finished(output) if output.code == Some(0)),
                "{part}: {ended:?}"
            );
        }
    }

    #[test]
    fn a_process_that_hangs_is_too_long_for_the_editor() {
        let ended = followed("hangs", false);
        assert!(matches!(ended, Ended::TimedOut), "{ended:?}");
    }

    #[test]
    fn looking_after_a_tool_that_hangs_is_no_work_for_the_editor() {
        let ended = followed("works", true);
        assert!(matches!(ended, Ended::TimedOut), "{ended:?}");
    }
}
