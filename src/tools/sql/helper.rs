use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead as _, BufReader, Read};
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::ENGINE;
use super::apart::{Answer, Asked, HELPER, READY, Reply, Request, Work, read_answer, why_silent};
use super::dialect::Learned;
use crate::child::{Limits, Question, Served, Stopped};

pub(super) struct Helper {
    served: Served,
    next: Mutex<u64>,
    open: Arc<Mutex<Open>>,
    warm: Mutex<BTreeSet<PathBuf>>,
}

enum Told {
    Reply(Box<(Reply, Learned)>),
    Panicked(String),
    Ended,
}

struct Open {
    waiting: BTreeMap<u64, Asker>,
    running: BTreeMap<u64, Asker>,
    most_running: usize,
    over: bool,
}

struct Asker {
    question: Arc<Question>,
    tell: Sender<Told>,
}

impl Open {
    const fn new(most_running: usize) -> Self {
        Self {
            waiting: BTreeMap::new(),
            running: BTreeMap::new(),
            most_running,
            over: false,
        }
    }

    fn start_the_next(&mut self) {
        while self.running.len() < self.most_running
            && let Some((id, asker)) = self.waiting.pop_first()
        {
            asker.question.start();
            drop(self.running.insert(id, asker));
        }
    }
}

pub(super) enum Outcome {
    Answered(Reply, Learned),
    Panicked(String),
    Stopped(Stopped),
    Ended,
    NeverStarted,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

const PAUSES: [Duration; 3] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
];

enum NotStarted {
    Failed(String),
    Hung(String),
}

impl NotStarted {
    fn reason(self) -> String {
        let (Self::Failed(reason) | Self::Hung(reason)) = self;
        reason
    }
}

impl Helper {
    fn start(threads: usize) -> Result<Self, NotStarted> {
        Self::try_to_start(threads, false)
    }

    fn start_patiently(threads: usize) -> Result<Self, NotStarted> {
        Self::try_to_start(threads, true)
    }

    fn try_to_start(threads: usize, waits: bool) -> Result<Self, NotStarted> {
        let mut started = Self::start_once(threads, waits);
        for pause in PAUSES {
            if !matches!(started, Err(NotStarted::Failed(_))) {
                break;
            }
            std::thread::sleep(pause);
            started = Self::start_once(threads, waits);
        }
        started
    }

    fn start_once(threads: usize, waits: bool) -> Result<Self, NotStarted> {
        static STARTING: Mutex<()> = Mutex::new(());
        let told = |error: std::io::Error| NotStarted::Failed(error.to_string());
        let one_at_a_time = lock(&STARTING);
        let open = Arc::new(Mutex::new(Open::new(threads)));
        let questions = Arc::clone(&open);
        let (listens_to, listener) = mpsc::channel();
        drop(
            std::thread::Builder::new()
                .name("rasp-sql".to_owned())
                .spawn(move || {
                    if let Ok(replies) = listener.recv() {
                        listen(replies, &questions);
                    }
                })
                .map_err(told)?,
        );
        let mut command = crate::child::rasp_for_all_threads().map_err(told)?;
        let command = command
            .arg(HELPER)
            .env("RAYON_NUM_THREADS", threads.to_string());
        let mut start = || Served::start(command, ENGINE);
        let started = if waits {
            rasp_write::once_a_program_can_start(start)
        } else {
            start()
        };
        let (served, mut replies) = started.map_err(told)?;
        drop(one_at_a_time);
        let mut greeting = String::new();
        let question = served.question(Limits::to_start());
        question.start();
        let greeted = replies.read_line(&mut greeting);
        let reason = match question.finish().map(|()| greeted) {
            Ok(Ok(_)) if greeting == READY => {
                drop(listens_to.send(replies));
                return Ok(Self {
                    served,
                    next: Mutex::new(first_id()),
                    open,
                    warm: Mutex::new(BTreeSet::new()),
                });
            }
            Ok(Ok(_)) => {
                let why = served.end().map_or("its process was lost", why_silent);
                return Err(NotStarted::Failed(why.to_owned()));
            }
            Ok(Err(error)) => told(error),
            Err(stopped) => NotStarted::Hung(stopped.to_string()),
        };
        drop(served.end());
        Err(reason)
    }

    pub(super) fn ask(&self, request: &Request, limits: Limits) -> Outcome {
        let warms = limits.is_short() && !matches!(request.work, Work::Scope { .. });
        let folder = request.path().parent().map(PathBuf::from);
        let folder = folder.filter(|folder| warms && !lock(&self.warm).contains(folder));
        if let Some(folder) = folder {
            let outcome = self.ask_once(&request.to_warm(), Limits::to_start());
            if !matches!(outcome, Outcome::Answered(..)) {
                return outcome;
            }
            _ = lock(&self.warm).insert(folder);
        }
        self.ask_once(request, limits)
    }

    fn ask_once(&self, request: &Request, limits: Limits) -> Outcome {
        let question = Arc::new(self.served.question(limits));
        let (tell, answer) = mpsc::channel();
        let asker = Asker {
            question: Arc::clone(&question),
            tell,
        };
        if self.send(request, asker).is_err() {
            return Outcome::Ended;
        }
        match (answer.recv(), question.finish()) {
            (Ok(Told::Reply(told)), _) => {
                let (reply, learned) = *told;
                Outcome::Answered(reply, learned)
            }
            (_, Err(stopped)) => Outcome::Stopped(stopped),
            (Ok(Told::Panicked(reason)), _) => Outcome::Panicked(reason),
            (Ok(Told::Ended), _) => Outcome::Ended,
            (Err(_), _) => Outcome::NeverStarted,
        }
    }

    fn send(&self, request: &Request, asker: Asker) -> Result<(), std::io::Error> {
        let mut next = lock(&self.next);
        let id = *next;
        let line = Asked { id, request }.to_line()?;
        let mut open = lock(&self.open);
        if open.over {
            return Ok(());
        }
        drop(open.waiting.insert(id, asker));
        open.start_the_next();
        drop(open);
        *next += 1;
        drop(self.served.send(&line));
        drop(next);
        Ok(())
    }

    pub(super) fn end(&self) -> std::io::Result<ExitStatus> {
        self.served.end()
    }
}

fn first_id() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::hash::RandomState::new().build_hasher().finish() >> 1_u32
}

fn listen(replies: impl Read, open: &Mutex<Open>) {
    let mut replies = BufReader::new(replies);
    let panic = tell_answers(&mut replies, open);
    let mut ended = lock(open);
    ended.over = true;
    ended.waiting.clear();
    for asker in std::mem::take(&mut ended.running).into_values() {
        let told = panic.clone().map_or(Told::Ended, Told::Panicked);
        drop(asker.tell.send(told));
    }
    drop(ended);
    drop(std::io::copy(&mut replies, &mut std::io::sink()));
}

fn tell_answers(replies: &mut BufReader<impl Read>, open: &Mutex<Open>) -> Option<String> {
    loop {
        let mut line = String::new();
        _ = replies.read_line(&mut line).ok()?;
        match read_answer(&line)? {
            Answer::Panicked(reason) => return Some(reason),
            Answer::Workers(workers) => lock(open).most_running = workers,
            Answer::Told { id, reply, learned } => {
                let mut open = lock(open);
                let asker = open.running.remove(&id)?;
                open.start_the_next();
                drop(open);
                drop(asker.tell.send(Told::Reply(Box::new((reply, *learned)))));
            }
        }
    }
}

enum Shared {
    None,
    Runs(Arc<Helper>),
    CannotStart(String),
}

impl Shared {
    fn take(&mut self) -> Option<Arc<Helper>> {
        match std::mem::replace(self, Self::None) {
            Self::Runs(helper) => Some(helper),
            other => {
                *self = other;
                None
            }
        }
    }
}

static SHARED: Mutex<Shared> = Mutex::new(Shared::None);

fn most_at_once() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    crate::fmt::thread_count().min(cores)
}

pub(super) fn shared() -> Result<Arc<Helper>, String> {
    let mut shared = lock(&SHARED);
    if matches!(*shared, Shared::None) {
        let threads = most_at_once();
        let started = Helper::start(threads).or_else(|_| {
            let place = Place::wait_for(1);
            let started = Helper::start_patiently(threads);
            drop(place);
            started
        });
        *shared = match started {
            Ok(helper) => Shared::Runs(Arc::new(helper)),
            Err(error) => Shared::CannotStart(error.reason()),
        };
    }
    match &*shared {
        Shared::Runs(helper) => Ok(Arc::clone(helper)),
        Shared::CannotStart(reason) => Err(reason.clone()),
        Shared::None => Err(String::new()),
    }
}

pub(super) fn replace(broken: &Arc<Helper>) {
    let mut shared = lock(&SHARED);
    if matches!(&*shared, Shared::Runs(helper) if Arc::ptr_eq(helper, broken))
        && let Some(helper) = shared.take()
    {
        drop(helper.end());
    }
}

pub(crate) fn end_helpers() {
    let helper = lock(&SHARED).take();
    if let Some(helper) = helper {
        drop(helper.end());
    }
}

struct Alone {
    running: usize,
}

static ALONE: Mutex<Alone> = Mutex::new(Alone { running: 0 });
static ONE_LESS: Condvar = Condvar::new();

struct Place {
    threads: usize,
}

impl Place {
    fn wait_for(most: usize) -> Self {
        let mut alone = ONE_LESS
            .wait_while(lock(&ALONE), |alone| alone.running >= most)
            .unwrap_or_else(PoisonError::into_inner);
        alone.running += 1;
        let threads = most_at_once().div_ceil(alone.running);
        drop(alone);
        Self { threads }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&ALONE).running -= 1;
        ONE_LESS.notify_all();
    }
}

#[cfg(unix)]
const OPEN_FILES_FOR_EACH: u64 = 8;

fn most_alone() -> usize {
    let workers = most_at_once();
    #[cfg(unix)]
    if let Ok((files, _)) =
        nix::sys::resource::getrlimit(nix::sys::resource::Resource::RLIMIT_NOFILE)
    {
        let fitting = usize::try_from(files.div_euclid(OPEN_FILES_FOR_EACH));
        return workers.min(fitting.unwrap_or(usize::MAX)).max(1);
    }
    workers
}

pub(super) fn ask_alone(
    request: &Request,
    limits: Limits,
) -> Result<(Outcome, std::io::Result<ExitStatus>), String> {
    let mut place = Place::wait_for(most_alone());
    let mut started = Helper::start(place.threads);
    let mut shared = None;
    if started.is_err() {
        drop(place);
        if let Some(helper) = shared.insert(lock(&SHARED)).take() {
            drop(helper.end());
        }
        place = Place::wait_for(1);
        started = Helper::start_patiently(place.threads);
    }
    let helper = started.map_err(NotStarted::reason)?;
    let outcome = helper.ask(request, limits);
    let ended = helper.end();
    drop(place);
    drop(shared);
    Ok((outcome, ended))
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};

    use super::{Asker, Open, Told, listen};
    use crate::child::{Limits, Served};
    use crate::tools::sql::apart::Reply;

    fn ask(ids: &[u64], most_running: usize) -> (Mutex<Open>, Vec<Receiver<Told>>) {
        let mut open = Open::new(most_running);
        let mut command = Command::new(std::env::current_exe().unwrap());
        let (served, _) = Served::start(command.arg("--list"), "test").unwrap();
        let answers = ids.iter().map(|id| {
            let (tell, answer) = mpsc::channel();
            let question = Arc::new(served.question(Limits::to_start()));
            drop(open.waiting.insert(*id, Asker { question, tell }));
            answer
        });
        let answers = answers.collect();
        open.start_the_next();
        (Mutex::new(open), answers)
    }

    fn told(id: u64, text: &str) -> String {
        format!("{{\"Told\":{{\"id\":{id},\"reply\":{{\"Text\":{text:?}}},\"learned\":{{}}}}}}\n")
    }

    fn texts(most_running: usize, lines: &str) -> Vec<String> {
        let (open, answers) = ask(&[7, 8, 9], most_running);
        listen(lines.as_bytes(), &open);
        assert!(open.lock().unwrap().over);
        answers
            .iter()
            .map(|answer| match answer.recv() {
                Ok(Told::Reply(told)) => match *told {
                    (Reply::Text(text), _) => text,
                    (other, _) => panic!("{other:?}"),
                },
                Ok(Told::Panicked(reason)) => format!("panicked: {reason}"),
                Ok(Told::Ended) => "ended".to_owned(),
                Err(_) => "never started".to_owned(),
            })
            .collect()
    }

    #[test]
    fn every_answer_goes_to_its_own_question() {
        let (first, second, third) = (told(7, "a\n"), told(8, "b"), told(9, "c"));
        for lines in [[&first, &second, &third], [&second, &first, &third]] {
            let lines = lines.map(String::as_str).concat();
            assert_eq!(texts(2, &lines), ["a\n", "b", "c"]);
        }
    }

    #[test]
    fn only_questions_that_started_are_blamed_for_an_early_end() {
        assert_eq!(texts(1, ""), ["ended", "never started", "never started"]);
        let first = told(7, "a");
        assert_eq!(texts(2, &first), ["a", "ended", "ended"]);
        assert_eq!(texts(1, &first), ["a", "ended", "never started"]);
        let panics = [&*first, "{\"Panicked\":\"why\"}\n"].concat();
        assert_eq!(texts(1, &panics), ["a", "panicked: why", "never started"]);
    }

    #[test]
    fn a_helper_with_fewer_threads_starts_fewer_questions() {
        let fewer = ["{\"Workers\":1}\n", &told(7, "a"), &told(8, "b")].concat();
        assert_eq!(texts(2, &fewer), ["a", "b", "ended"]);
        let fewer = ["{\"Workers\":1}\n", &told(7, "a")].concat();
        assert_eq!(texts(2, &fewer), ["a", "ended", "never started"]);
    }

    #[test]
    fn nothing_counts_after_a_line_that_is_no_whole_answer() {
        let (first, second) = (told(7, "a"), told(8, "b"));
        for bad in [
            "printed\n",
            "\n",
            &told(6, "to nobody"),
            &told(7, "a second time"),
        ] {
            let lines = [&*first, bad, &second].concat();
            assert_eq!(texts(3, &lines), ["a", "ended", "ended"], "{bad}");
        }
        let nothing = ["ended"; 3];
        assert_eq!(texts(3, &format!("printed{first}{second}")), nothing);
        assert_eq!(texts(3, &format!("{}{second}", first.trim_end())), nothing);
        let lines = format!("{first}{}", second.trim_end());
        assert_eq!(texts(3, &lines), ["a", "ended", "ended"]);
    }
}
