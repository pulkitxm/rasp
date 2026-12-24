use std::io::{BufRead as _, Error, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use serde::{Deserialize, Serialize};

use super::helper::{self, Outcome};
use crate::child::Limits;
use crate::tools::Found;

pub(crate) const HELPER: &str = "--sql-helper";
pub(super) const READY: &str = concat!("rasp ", env!("CARGO_PKG_VERSION"), " reads SQL\n");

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
    pub(super) fn to_warm(&self) -> Self {
        Self {
            work: Work::Warm,
            path: self.path.clone(),
            text: String::new(),
        }
    }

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
pub(super) struct Asked<T> {
    pub(super) id: u64,
    pub(super) request: T,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Answer {
    Told { id: u64, reply: Reply },
    Panicked(String),
}

fn to_line(message: &impl Serialize) -> Result<Vec<u8>, Error> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    Ok(line)
}

impl<T: Serialize> Asked<T> {
    pub(super) fn to_line(&self) -> Result<Vec<u8>, Error> {
        to_line(self)
    }
}

pub(super) fn read_answer(line: &str) -> Option<Answer> {
    serde_json::from_str(line.strip_suffix('\n')?).ok()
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
        .unwrap_or_else(|reason| Reply::Crashed(format!("sqruff could not start: {reason}")))
}

fn answer_apart(request: &Request, limits: Limits) -> Result<Reply, String> {
    let shared = helper::shared()?;
    let outcome = shared.ask(request, limits);
    if let Outcome::Answered(reply) = outcome {
        return Ok(reply);
    }
    helper::replace(&shared);
    if let Outcome::Stopped(stopped) = &outcome
        && stopped.ran_out_of_time()
    {
        return Ok(Reply::Crashed(stopped.to_string()));
    }
    let (outcome, ended) = helper::ask_alone(request, limits)?;
    let reason = match outcome {
        Outcome::Answered(reply) => return Ok(reply),
        Outcome::Stopped(stopped) => return Ok(Reply::Crashed(stopped.to_string())),
        Outcome::Panicked(panic) => panic,
        Outcome::Ended => match ended {
            Ok(status) if status.success() => "it gave no answer that rasp can read".to_owned(),
            Ok(status) => format!("it ended with {status}"),
            Err(error) => error.to_string(),
        },
    };
    let reason = reason.trim_end_matches('.');
    Ok(Reply::Crashed(format!("sqruff crashed: {reason}")))
}

fn send(answer: &Answer) -> Result<(), Error> {
    let line = to_line(answer)?;
    let mut out = std::io::stdout().lock();
    out.write_all(&line)?;
    out.flush()
}

pub(crate) fn serve() -> ExitCode {
    std::panic::set_hook(Box::new(|panic| {
        let reason = panic.payload_as_str().unwrap_or("no reason given");
        drop(send(&Answer::Panicked(reason.to_owned())));
    }));
    match answer_all() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn answer_all() -> Result<(), Error> {
    let mut out = std::io::stdout();
    out.write_all(READY.as_bytes())?;
    out.flush()?;
    let free = Arc::new(AtomicUsize::new(0));
    let (requests, waiting) = mpsc::channel::<Asked<Request>>();
    let waiting = Arc::new(Mutex::new(waiting));
    for line in std::io::stdin().lock().lines() {
        let asked = serde_json::from_str(&line?)?;
        let has_free = free.fetch_update(Ordering::AcqRel, Ordering::Acquire, |free| {
            free.checked_sub(1)
        });
        if has_free.is_err() {
            let (free, waiting) = (Arc::clone(&free), Arc::clone(&waiting));
            drop(
                std::thread::Builder::new()
                    .stack_size(crate::fmt::STACK_SIZE)
                    .spawn(move || answer_each(&waiting, &free))?,
            );
        }
        requests.send(asked).map_err(Error::other)?;
    }
    Ok(())
}

fn answer_each(
    waiting: &Mutex<mpsc::Receiver<Asked<Request>>>,
    free: &AtomicUsize,
) -> Result<(), Error> {
    loop {
        let next = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok(Asked { id, request }) = next else {
            return Ok(());
        };
        let reply = super::answer(&request);
        _ = free.fetch_add(1, Ordering::AcqRel);
        send(&Answer::Told { id, reply })?;
    }
}
