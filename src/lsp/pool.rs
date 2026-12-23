use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write as _};
use std::path::PathBuf;
use std::process::Stdio;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TryRecvError, after, bounded, never, select, unbounded};

use super::worker::{Job, Kind, Source};
use crate::process_tree::ProcessTree;

const LIMIT: Duration = Duration::from_secs(30);
const EXTERNAL_LIMIT: Duration = Duration::from_mins(5);
const CLOSING: Duration = Duration::from_secs(3);
const MOST_EXTERNAL: usize = 2;
const REFILL_AFTER: Duration = Duration::from_millis(40);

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Work {
    Worker(Kind),
    Format(PathBuf, Vec<String>),
}

#[derive(Debug)]
struct Order<T> {
    work: Work,
    input: Vec<u8>,
    external: bool,
    token: T,
    cancelled: Receiver<()>,
}

#[derive(Debug)]
pub(super) struct Pool<T> {
    orders: Sender<Order<T>>,
    attendant: JoinHandle<()>,
}

impl<T: Send + 'static> Pool<T> {
    pub(super) fn new(done: Sender<(T, Ended)>) -> Self {
        let (orders, waiting) = unbounded();
        Self {
            orders,
            attendant: thread::spawn(move || attend(&waiting, done)),
        }
    }

    pub(super) fn close(self) {
        drop(self.orders);
        drop(self.attendant.join());
    }

    pub(super) fn analyze(&self, kind: Kind, job: &Job, token: T) -> Cancel {
        self.order(
            Work::Worker(kind),
            serde_json::to_vec(job).unwrap_or_default(),
            job.source == Source::Disk,
            token,
        )
    }

    pub(super) fn format(
        &self,
        folder: PathBuf,
        args: Vec<String>,
        text: String,
        token: T,
    ) -> Cancel {
        self.order(Work::Format(folder, args), text.into_bytes(), false, token)
    }

    fn order(&self, work: Work, input: Vec<u8>, external: bool, token: T) -> Cancel {
        let (cancel, cancelled) = bounded(0);
        drop(self.orders.send(Order {
            work,
            input,
            external,
            token,
            cancelled,
        }));
        Cancel(cancel)
    }
}

struct Desk<T> {
    done: Sender<(T, Ended)>,
    freed: Sender<bool>,
    queue: VecDeque<Order<T>>,
    spares: BTreeMap<Kind, ProcessTree>,
    running: usize,
    running_external: usize,
    most: usize,
}

const KINDS: [Kind; 3] = [Kind::Check, Kind::Lint, Kind::Spell];

fn attend<T: Send + 'static>(orders: &Receiver<Order<T>>, done: Sender<(T, Ended)>) {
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
    };
    loop {
        let refill = if desk.running == 0 && desk.missing().is_some() {
            after(REFILL_AFTER)
        } else {
            never()
        };
        select! {
            recv(orders) -> order => match order {
                Ok(order) if matches!(order.work, Work::Format(..)) => desk.queue.push_front(order),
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

impl<T: Send + 'static> Desk<T> {
    fn missing(&self) -> Option<Kind> {
        KINDS
            .into_iter()
            .find(|kind| !self.spares.contains_key(kind))
    }

    fn refill(&mut self) {
        if let Some(kind) = self.missing()
            && let Ok(spare) = start(&Work::Worker(kind))
        {
            drop(self.spares.insert(kind, spare));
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

    fn take(&mut self, order: Order<T>) {
        let gone = order.cancelled.try_recv();
        if gone.is_err_and(|error| error == TryRecvError::Disconnected) {
            drop(self.done.send((order.token, Ended::Cancelled)));
            return;
        }
        let spare = match &order.work {
            Work::Worker(kind) => self.spares.remove(kind).and_then(alive),
            Work::Format(..) => None,
        };
        let child = spare.map_or_else(|| start(&order.work), Ok);
        let done = self.done.clone();
        let freed = self.freed.clone();
        self.running += 1;
        self.running_external += usize::from(order.external);
        drop(thread::spawn(move || {
            let ended = child.map_or_else(
                |error| Ended::Failed(format!("cannot start rasp: {error}")),
                |child| follow(child, order.input, order.external, &order.cancelled),
            );
            drop(done.send((order.token, ended)));
            _ = freed.send(order.external);
        }));
    }
}

fn alive(mut child: ProcessTree) -> Option<ProcessTree> {
    matches!(child.try_wait(), Ok(None)).then_some(child)
}

fn start(work: &Work) -> std::io::Result<ProcessTree> {
    let mut command = crate::child::rasp()?;
    match work {
        Work::Worker(kind) => {
            let name = match kind {
                Kind::Check => "check",
                Kind::Lint => "lint",
                Kind::Spell => "spell",
            };
            _ = command.args(["lsp", "--worker", name]);
        }
        Work::Format(folder, args) => {
            _ = command.arg("fmt").args(args).current_dir(folder);
        }
    }
    ProcessTree::foreground(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> Receiver<Vec<u8>> {
    let (send, receive) = bounded(1);
    drop(thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut bytes));
        }
        drop(send.send(bytes));
    }));
    receive
}

fn follow(
    mut child: ProcessTree,
    input: Vec<u8>,
    external: bool,
    cancelled: &Receiver<()>,
) -> Ended {
    let stdin = child.take_stdin();
    let stdout = drain(child.take_stdout());
    let stderr = drain(child.take_stderr());
    drop(thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            drop(stdin.write_all(&input));
        }
    }));
    let limit = after(if external { EXTERNAL_LIMIT } else { LIMIT });
    let stopped = |mut child: ProcessTree| {
        if external {
            drop(crate::child::end(&mut child));
        }
        child.kill();
    };
    let stdout = select! {
        recv(stdout) -> bytes => bytes.unwrap_or_default(),
        recv(cancelled) -> _ => {
            stopped(child);
            return Ended::Cancelled;
        }
        recv(limit) -> _ => {
            stopped(child);
            return Ended::TimedOut;
        }
    };
    match child.wait() {
        Ok(status) => Ended::Finished(Output {
            stdout,
            stderr: String::from_utf8_lossy(&stderr.recv().unwrap_or_default()).into_owned(),
            code: status.code(),
        }),
        Err(error) => Ended::Failed(error.to_string()),
    }
}
