use std::io::{BufRead as _, Error, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};

use serde::{Deserialize, Serialize};

use super::SQRUFF;
use super::pool::{self, Helper};
use crate::child::{Limits, Served, Stopped};
use crate::tools::Found;

pub(crate) const HELPER: &str = "--sql-helper";
const READY: &str = concat!("rasp ", env!("CARGO_PKG_VERSION"), " reads SQL\n");

#[cfg(unix)]
mod native {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    use std::path::{Path, PathBuf};

    pub(super) type Unit = u8;

    pub(super) fn units(path: &Path) -> Vec<Unit> {
        path.as_os_str().as_bytes().to_vec()
    }

    pub(super) fn path(units: Vec<Unit>) -> PathBuf {
        OsString::from_vec(units).into()
    }
}

#[cfg(windows)]
mod native {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
    use std::path::{Path, PathBuf};

    pub(super) type Unit = u16;

    pub(super) fn units(path: &Path) -> Vec<Unit> {
        path.as_os_str().encode_wide().collect()
    }

    pub(super) fn path(units: Vec<Unit>) -> PathBuf {
        OsString::from_wide(&units).into()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Work {
    Warm,
    Format,
    Fix,
    Lint {
        shown: String,
    },
    Keeps {
        after: String,
    },
    Scope {
        files: Files,
        formats: bool,
        stdin: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Files(Vec<Vec<native::Unit>>);

impl Files {
    pub(super) fn new(files: &[&Path]) -> Self {
        Self(files.iter().map(|file| native::units(file)).collect())
    }

    pub(super) fn paths(&self) -> Vec<PathBuf> {
        self.0.iter().cloned().map(native::path).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Verdict {
    In,
    Out,
    Skipped(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Request {
    pub(super) work: Work,
    path: Vec<native::Unit>,
    pub(super) text: String,
}

impl Request {
    pub(super) fn path(&self) -> PathBuf {
        native::path(self.path.clone())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply {
    Warm,
    Text(String),
    Fixed {
        text: String,
        later: Option<String>,
    },
    Unparsed(String),
    Refused(String),
    Linted {
        found: Vec<Found>,
        unparsed: Option<String>,
    },
    Keeps(bool),
    Scoped(Vec<Verdict>),
    Failed(String),
    Crashed(String),
}

#[derive(Serialize, Deserialize)]
struct Asked<T> {
    id: u64,
    request: T,
}

#[derive(Serialize, Deserialize)]
struct Answered {
    id: u64,
    reply: Result<Reply, String>,
}

static STARTING: Mutex<()> = Mutex::new(());
static ANSWERING: AtomicU64 = AtomicU64::new(0);

pub(super) fn start() -> Result<Served, String> {
    let told = |error: Error| error.to_string();
    let one_at_a_time = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut command = crate::child::rasp_for_all_threads().map_err(told)?;
    let mut helper = Served::start(command.arg(HELPER), SQRUFF).map_err(told)?;
    drop(one_at_a_time);
    let greeted = helper.ask(Limits::to_start(), |_, replies| {
        let mut greeting = String::new();
        _ = replies.read_line(&mut greeting)?;
        Ok(greeting == READY)
    });
    let reason = match greeted {
        Ok(Ok(true)) => return Ok(helper),
        Ok(Ok(false)) => "its process gave no answer".to_owned(),
        Ok(Err(error)) => told(error),
        Err(stopped) => stopped.to_string(),
    };
    drop(helper.end());
    Err(reason)
}

fn new_id() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::hash::RandomState::new().build_hasher().finish()
}

fn read_answer(line: &str, id: u64) -> Option<Result<Reply, String>> {
    let answered: Answered = serde_json::from_str(line).ok()?;
    (line.ends_with('\n') && answered.id == id).then_some(answered.reply)
}

enum Outcome {
    Answered(Reply),
    Panicked(String),
    Stopped(Stopped),
    Ended,
}

impl Outcome {
    const fn may_change(&self, used: bool) -> bool {
        match self {
            Self::Stopped(stopped) => used && !stopped.ran_out_of_time(),
            Self::Ended => true,
            Self::Answered(_) | Self::Panicked(_) => false,
        }
    }
}

fn ask(helper: &mut Served, request: &Request, limits: Limits) -> Outcome {
    let asked = Asked {
        id: new_id(),
        request,
    };
    let talked = helper.ask(limits, |requests, replies| {
        let mut line = serde_json::to_vec(&asked)?;
        line.push(b'\n');
        requests.write_all(&line)?;
        requests.flush()?;
        drop(line);
        let mut line = String::new();
        _ = replies.read_line(&mut line)?;
        Ok(read_answer(&line, asked.id))
    });
    match talked {
        Err(stopped) => Outcome::Stopped(stopped),
        Ok(Ok(Some(Ok(reply)))) => Outcome::Answered(reply),
        Ok(Ok(Some(Err(panic)))) => Outcome::Panicked(panic),
        Ok(_) => Outcome::Ended,
    }
}

pub(super) fn run(work: Work, path: &Path, text: &str) -> Reply {
    let limits = match &work {
        Work::Scope { files, .. } => Limits::per_batch(files.0.len()).enough_to_start(),
        _ => Limits::per_file(1),
    };
    let request = Request {
        work,
        path: native::units(path),
        text: text.to_owned(),
    };
    if cfg!(test) {
        return super::answer(&request);
    }
    answer_apart(&request, limits)
}

fn answer_apart(request: &Request, limits: Limits) -> Reply {
    let mut fresh = false;
    loop {
        let mut helper = match pool::take(fresh) {
            Ok(helper) => helper,
            Err(reason) => {
                return Reply::Crashed(format!("sqruff could not start: {reason}"));
            }
        };
        let used = helper.used;
        helper.used = true;
        let outcome = ask_warm(&mut helper, request, limits);
        if !fresh && outcome.may_change(used) {
            drop(helper.end());
            fresh = true;
            continue;
        }
        return finish(helper, outcome);
    }
}

fn ask_warm(helper: &mut Helper, request: &Request, limits: Limits) -> Outcome {
    let warms = limits.is_short() && !matches!(request.work, Work::Scope { .. });
    if warms && !helper.warm {
        let first = Request {
            work: Work::Warm,
            path: request.path.clone(),
            text: String::new(),
        };
        let outcome = ask(&mut helper.served, &first, Limits::to_start());
        if !matches!(outcome, Outcome::Answered(_)) {
            return outcome;
        }
        helper.warm = true;
    }
    ask(&mut helper.served, request, limits)
}

fn finish(helper: Helper, outcome: Outcome) -> Reply {
    let reason = match outcome {
        Outcome::Answered(reply) => {
            helper.give_back();
            return reply;
        }
        Outcome::Stopped(stopped) => {
            drop(helper.end());
            return Reply::Crashed(stopped.to_string());
        }
        Outcome::Panicked(panic) => {
            drop(helper.end());
            panic
        }
        Outcome::Ended => match helper.end() {
            Ok(status) if status.success() => "it gave no answer that rasp can read".to_owned(),
            Ok(status) => format!("it ended with {status}"),
            Err(error) => error.to_string(),
        },
    };
    Reply::Crashed(format!("sqruff crashed: {}", reason.trim_end_matches('.')))
}

fn send(reply: Result<Reply, String>) -> Result<(), Error> {
    let answered = Answered {
        id: ANSWERING.load(Ordering::Acquire),
        reply,
    };
    let mut line = serde_json::to_vec(&answered)?;
    line.push(b'\n');
    let mut out = std::io::stdout().lock();
    out.write_all(&line)?;
    out.flush()
}

pub(crate) fn serve() -> ExitCode {
    std::panic::set_hook(Box::new(|panic| {
        let reason = panic.payload_as_str().unwrap_or("no reason given");
        drop(send(Err(reason.to_owned())));
    }));
    let (over, ended) = mpsc::channel();
    let (requests, received) = mpsc::channel();
    let reading = Over(over.clone());
    let working = Over(over);
    let reader = std::thread::Builder::new().spawn(move || {
        let _reading = reading;
        read(&requests);
    });
    let worker = std::thread::Builder::new()
        .stack_size(crate::fmt::STACK_SIZE)
        .spawn(move || {
            let _working = working;
            work(received)
        });
    if reader.is_err() || worker.is_err() || ended.recv().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

struct Over(mpsc::Sender<()>);

impl Drop for Over {
    fn drop(&mut self) {
        _ = self.0.send(());
    }
}

fn read(requests: &mpsc::Sender<String>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            return;
        };
        if requests.send(line).is_err() {
            return;
        }
    }
}

fn work(requests: mpsc::Receiver<String>) -> Result<(), Error> {
    let mut out = std::io::stdout();
    out.write_all(READY.as_bytes())?;
    out.flush()?;
    for line in requests {
        let asked: Asked<Request> = serde_json::from_str(&line)?;
        ANSWERING.store(asked.id, Ordering::Release);
        send(Ok(super::answer(&asked.request)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Reply, read_answer};

    #[test]
    fn a_process_that_ended_is_worth_a_second_try_and_a_panic_is_not() {
        for used in [false, true] {
            assert!(Outcome::Ended.may_change(used));
            assert!(!Outcome::Panicked("a".to_owned()).may_change(used));
            assert!(!Outcome::Answered(Reply::Warm).may_change(used));
        }
    }

    #[test]
    fn only_a_whole_answer_to_this_question_counts() {
        let answer = "{\"id\":7,\"reply\":{\"Ok\":{\"Text\":\"SELECT 1;\\n\"}}}\n";
        assert!(matches!(
            read_answer(answer, 7),
            Some(Ok(Reply::Text(text))) if text == "SELECT 1;\n"
        ));
        assert!(read_answer(answer, 8).is_none());
        assert!(read_answer(answer.trim_end(), 7).is_none());
        assert!(read_answer(&format!("printed{answer}"), 7).is_none());
        assert!(read_answer(&format!("{answer}{answer}"), 7).is_none());
        assert!(read_answer("", 7).is_none());
    }
}
