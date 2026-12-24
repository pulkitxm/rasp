use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read};
use std::process::ExitStatus;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

use super::SQRUFF;
use super::apart::{Answer, Asked, HELPER, READY, Reply, Request, Work, read_answer};
use crate::child::{Limits, Served, Stopped};

pub(super) struct Helper {
    served: Served,
    open: Arc<Mutex<Open>>,
    warm: OnceLock<()>,
}

type Told = Result<Reply, String>;

#[derive(Default)]
struct Open {
    questions: BTreeMap<u64, Sender<Told>>,
    over: bool,
}

pub(super) enum Outcome {
    Answered(Reply),
    Panicked(String),
    Stopped(Stopped),
    Ended,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Helper {
    fn start() -> Result<Self, String> {
        static GAVE_UP: OnceLock<String> = OnceLock::new();
        static STARTING: Mutex<()> = Mutex::new(());
        if let Some(reason) = GAVE_UP.get() {
            return Err(reason.clone());
        }
        let told = |error: std::io::Error| error.to_string();
        let one_at_a_time = lock(&STARTING);
        let mut command = crate::child::rasp_for_all_threads().map_err(told)?;
        let (served, mut replies) = Served::start(command.arg(HELPER), SQRUFF).map_err(told)?;
        drop(one_at_a_time);
        let mut greeting = String::new();
        let greeted = served.within(Limits::to_start(), || replies.read_line(&mut greeting));
        let reason = match greeted {
            Ok(Ok(_)) if greeting == READY => {
                let open = Arc::<Mutex<Open>>::default();
                let questions = Arc::clone(&open);
                let listener = std::thread::Builder::new()
                    .name("rasp-sql".to_owned())
                    .spawn(move || listen(replies, &questions));
                match listener {
                    Ok(_) => {
                        return Ok(Self {
                            served,
                            open,
                            warm: OnceLock::new(),
                        });
                    }
                    Err(error) => told(error),
                }
            }
            Ok(Ok(_)) => "its process gave no answer".to_owned(),
            Ok(Err(error)) => told(error),
            Err(stopped) => stopped.to_string(),
        };
        drop(served.end());
        Err(GAVE_UP.get_or_init(|| reason).clone())
    }

    pub(super) fn ask(&self, request: &Request, limits: Limits) -> Outcome {
        let warms = limits.is_short() && !matches!(request.work, Work::Scope { .. });
        if warms && self.warm.get().is_none() {
            let outcome = self.ask_once(&request.to_warm(), Limits::to_start());
            if !matches!(outcome, Outcome::Answered(_)) {
                return outcome;
            }
            _ = self.warm.set(());
        }
        self.ask_once(request, limits)
    }

    fn ask_once(&self, request: &Request, limits: Limits) -> Outcome {
        let Some((id, answer)) = self.open_question() else {
            return Outcome::Ended;
        };
        let line = Asked { id, request }.to_line();
        let told = self.served.within(limits, || {
            if line.and_then(|line| self.served.send(&line)).is_err() {
                return None;
            }
            answer.recv().ok()
        });
        drop(lock(&self.open).questions.remove(&id));
        match told {
            Ok(Some(Ok(reply))) => Outcome::Answered(reply),
            Ok(Some(Err(panic))) => Outcome::Panicked(panic),
            Ok(None) => Outcome::Ended,
            Err(stopped) => Outcome::Stopped(stopped),
        }
    }

    fn open_question(&self) -> Option<(u64, Receiver<Told>)> {
        let (tell, answer) = mpsc::channel();
        let mut open = lock(&self.open);
        if open.over {
            return None;
        }
        let mut id = new_id();
        while open.questions.contains_key(&id) {
            id = new_id();
        }
        drop(open.questions.insert(id, tell));
        drop(open);
        Some((id, answer))
    }

    pub(super) fn end(&self) -> std::io::Result<ExitStatus> {
        self.served.end()
    }
}

fn new_id() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::hash::RandomState::new().build_hasher().finish()
}

fn listen(replies: impl Read, open: &Mutex<Open>) {
    let mut replies = BufReader::new(replies);
    let panic = tell_answers(&mut replies, open);
    let mut open_now = lock(open);
    open_now.over = true;
    for tell in std::mem::take(&mut open_now.questions).into_values() {
        if let Some(panic) = &panic {
            drop(tell.send(Err(panic.clone())));
        }
    }
    drop(open_now);
    drop(std::io::copy(&mut replies, &mut std::io::sink()));
}

fn tell_answers(replies: &mut BufReader<impl Read>, open: &Mutex<Open>) -> Option<String> {
    loop {
        let mut line = String::new();
        _ = replies.read_line(&mut line).ok()?;
        match read_answer(&line)? {
            Answer::Panicked(reason) => return Some(reason),
            Answer::Told { id, reply } => {
                let tell = lock(open).questions.remove(&id)?;
                drop(tell.send(Ok(reply)));
            }
        }
    }
}

static SHARED: Mutex<Option<Arc<Helper>>> = Mutex::new(None);

pub(super) fn shared() -> Result<Arc<Helper>, String> {
    let mut shared = lock(&SHARED);
    if let Some(helper) = &*shared {
        return Ok(Arc::clone(helper));
    }
    let helper = Arc::new(Helper::start()?);
    *shared = Some(Arc::clone(&helper));
    drop(shared);
    Ok(helper)
}

pub(super) fn replace(broken: &Arc<Helper>) {
    let mut shared = lock(&SHARED);
    if let Some(helper) = shared.take_if(|helper| Arc::ptr_eq(helper, broken)) {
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

struct Place;

impl Place {
    fn wait_for() -> Self {
        let most = most_alone();
        let mut alone = ONE_LESS
            .wait_while(lock(&ALONE), |alone| alone.running >= most)
            .unwrap_or_else(PoisonError::into_inner);
        alone.running += 1;
        drop(alone);
        Self
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&ALONE).running -= 1;
        ONE_LESS.notify_one();
    }
}

const OPEN_FILES_FOR_EACH: u64 = 8;

fn most_alone() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    #[cfg(unix)]
    if let Ok((files, _)) =
        nix::sys::resource::getrlimit(nix::sys::resource::Resource::RLIMIT_NOFILE)
    {
        let fitting = usize::try_from(files.div_euclid(OPEN_FILES_FOR_EACH));
        return cores.min(fitting.unwrap_or(usize::MAX)).max(1);
    }
    cores
}

pub(super) fn ask_alone(
    request: &Request,
    limits: Limits,
) -> Result<(Outcome, std::io::Result<ExitStatus>), String> {
    let place = Place::wait_for();
    let helper = Helper::start()?;
    let outcome = helper.ask(request, limits);
    let ended = helper.end();
    drop(place);
    Ok((outcome, ended))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Receiver};

    use super::{Open, Told, listen};
    use crate::tools::sql::apart::Reply;

    fn ask(ids: &[u64]) -> (Mutex<Open>, Vec<Receiver<Told>>) {
        let mut open = Open::default();
        let answers = ids.iter().map(|id| {
            let (tell, answer) = mpsc::channel();
            drop(open.questions.insert(*id, tell));
            answer
        });
        let answers = answers.collect();
        (Mutex::new(open), answers)
    }

    fn told(id: u64, text: &str) -> String {
        format!("{{\"Told\":{{\"id\":{id},\"reply\":{{\"Text\":{text:?}}}}}}}\n")
    }

    fn texts(lines: &str) -> Vec<Option<String>> {
        let (open, answers) = ask(&[7, 8]);
        listen(lines.as_bytes(), &open);
        assert!(open.lock().unwrap().over);
        answers
            .iter()
            .map(|answer| match answer.recv() {
                Ok(Ok(Reply::Text(text))) => Some(text),
                Ok(Ok(other)) => panic!("{other:?}"),
                Ok(Err(panic)) => Some(format!("panic: {panic}")),
                Err(_) => None,
            })
            .collect()
    }

    #[test]
    fn every_answer_goes_to_its_own_question() {
        let (first, second) = (told(7, "a\n"), told(8, "b"));
        let both = [Some("a\n".to_owned()), Some("b".to_owned())];
        assert_eq!(texts(&[&*first, &second].concat()), both);
        assert_eq!(texts(&[&*second, &first].concat()), both);
    }

    #[test]
    fn nothing_counts_after_a_line_that_is_no_whole_answer() {
        let (first, second) = (told(7, "a"), told(8, "b"));
        let a = Some("a".to_owned());
        for bad in [
            "",
            "printed\n",
            "\n",
            &told(9, "to nobody"),
            &told(7, "a second time"),
        ] {
            let lines = [&*first, bad, if bad.is_empty() { "" } else { &second }].concat();
            assert_eq!(texts(&lines), [a.clone(), None], "{bad}");
        }
        assert_eq!(texts(&format!("printed{first}{second}")), [None, None]);
        assert_eq!(texts(&format!("{first}{}", second.trim_end())), [a, None]);
        assert_eq!(
            texts(&format!("{}{second}", first.trim_end())),
            [None, None]
        );
    }

    #[test]
    fn a_panic_reaches_every_open_question() {
        let lines = [&*told(8, "b"), "{\"Panicked\":\"why\"}\n"].concat();
        let both = [Some("panic: why".to_owned()), Some("b".to_owned())];
        assert_eq!(texts(&lines), both);
    }
}
