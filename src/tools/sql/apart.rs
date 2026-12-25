use std::io::{BufRead as _, Error, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};

use super::dialect::{self, Learned};
use super::helper::{self, Outcome};
use super::project::Project;
use crate::child::Limits;
use crate::fmt::stable::Settled;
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
    Settle,
    Fix,
    Lint {
        shown: String,
    },
    Keeps {
        formatted: String,
        after: String,
        dialect: Option<String>,
    },
    Scope {
        files: Files,
        formats: bool,
        stdin: bool,
    },
}

impl Work {
    const fn reads_the_file(&self) -> bool {
        matches!(self, Self::Settle | Self::Fix | Self::Lint { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Name {
    Text(String),
    Units(Vec<native::Unit>),
}

impl Name {
    pub(super) fn of(path: &Path) -> Self {
        path.to_str().map_or_else(
            || Self::Units(native::units(path)),
            |text| Self::Text(text.to_owned()),
        )
    }

    pub(super) fn path(&self) -> PathBuf {
        match self {
            Self::Text(text) => text.into(),
            Self::Units(units) => native::path(units.clone()),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Files(Vec<Name>);

impl Files {
    pub(super) fn new(files: &[&Path]) -> Self {
        Self(files.iter().map(|file| Name::of(file)).collect())
    }

    pub(super) fn paths(&self) -> Vec<PathBuf> {
        self.0.iter().map(Name::path).collect()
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
    path: Name,
    pub(super) text: String,
}

impl Request {
    pub(super) fn to_warm(&self) -> Self {
        Self {
            work: Work::Warm,
            path: Name::of(&self.path()),
            text: String::new(),
        }
    }

    pub(super) fn path(&self) -> PathBuf {
        self.path.path()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply {
    Warm,
    Fixed {
        text: String,
        later: Option<String>,
    },
    Settled(Settled),
    Unparsed(String),
    Refused(String),
    Linted {
        found: Vec<Found>,
        unparsed: Option<String>,
    },
    Keeps(bool),
    Scoped(Vec<Verdict>),
    Failed(String),
}

#[derive(Serialize, Deserialize)]
pub(super) struct Asked<T, P> {
    pub(super) id: u64,
    pub(super) request: T,
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub(super) project: Option<P>,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Answer {
    Told {
        id: u64,
        reply: Reply,
        #[serde(default, skip_serializing_if = "Learned::is_nothing")]
        learned: Learned,
    },
    Panicked(String),
    Workers(usize),
}

fn to_line(message: &impl Serialize) -> std::io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    Ok(line)
}

impl<T: Serialize, P: Serialize> Asked<T, P> {
    pub(super) fn to_line(&self) -> std::io::Result<Vec<u8>> {
        to_line(self)
    }
}

pub(super) fn read_answer(line: &str) -> Option<Answer> {
    serde_json::from_str(line.strip_suffix('\n')?).ok()
}

pub(super) fn run(work: Work, path: &Path, text: &str) -> Result<Reply> {
    let limits = match &work {
        Work::Scope { files, .. } => Limits::per_batch(files.0.len()).enough_to_start(),
        _ => Limits::per_file(1),
    };
    let request = Request {
        work,
        path: Name::of(path),
        text: text.to_owned(),
    };
    if cfg!(test) {
        return crate::fmt::on_large_stack(|| super::answer(&request));
    }
    let answered = answer_apart(&request, limits);
    let (reply, learned) = match answered {
        Ok((reply, learned)) => (Ok(reply), learned),
        Err(error) => (Err(error), Learned::default()),
    };
    if request.work.reads_the_file() {
        dialect::learn(path, learned);
    }
    reply
}

fn not_started(reason: &str) -> anyhow::Error {
    anyhow!("sqruff could not start: {reason}")
}

fn answer_apart(request: &Request, limits: Limits) -> Result<(Reply, Learned)> {
    loop {
        let shared = helper::shared().map_err(|reason| not_started(&reason))?;
        let outcome = shared.ask(request, limits);
        if let Outcome::Answered(reply, learned) = outcome {
            return Ok((reply, learned));
        }
        helper::replace(&shared);
        match outcome {
            Outcome::NeverStarted => {}
            Outcome::Stopped(stopped) if stopped.ran_out_of_time() => {
                return Err(stopped.into());
            }
            _ => break,
        }
    }
    let (outcome, ended) =
        helper::ask_alone(request, limits).map_err(|reason| not_started(&reason))?;
    let reason = match outcome {
        Outcome::Answered(reply, learned) => return Ok((reply, learned)),
        Outcome::Stopped(stopped) => return Err(stopped.into()),
        Outcome::Panicked(panic) => panic,
        Outcome::Ended | Outcome::NeverStarted => match ended {
            Ok(status) if status.success() => "it gave no answer that rasp can read".to_owned(),
            Ok(status) => format!("it ended with {status}"),
            Err(error) => error.to_string(),
        },
    };
    let reason = reason.trim_end_matches('.');
    Err(anyhow!("sqruff crashed: {reason}"))
}

fn send(answer: &Answer) -> std::io::Result<()> {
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

fn answer_all() -> std::io::Result<()> {
    let (requests, waiting) = mpsc::channel();
    let waiting = Arc::new(Mutex::new(waiting));
    let start_a_worker = || {
        let waiting = Arc::clone(&waiting);
        let worker = std::thread::Builder::new().stack_size(crate::fmt::STACK_SIZE);
        worker.spawn(move || answer_each(&waiting)).map(drop)
    };
    start_a_worker()?;
    let mut out = std::io::stdout();
    out.write_all(READY.as_bytes())?;
    out.flush()?;
    let (mut asked_before, mut workers) = (0, 1);
    let mut most = crate::fmt::worker_threads();
    for line in std::io::stdin().lock().lines() {
        let asked: Asked<Request, Project> = serde_json::from_str(&line?)?;
        if let Some(project) = &asked.project {
            dialect::read_configs_of(project);
        }
        if workers < most && asked_before >= workers {
            if start_a_worker().is_ok() {
                workers += 1;
            } else {
                most = workers;
                send(&Answer::Workers(most))?;
            }
        }
        asked_before += 1;
        requests.send(asked).map_err(Error::other)?;
    }
    Ok(())
}

fn answer_each(waiting: &Mutex<mpsc::Receiver<Asked<Request, Project>>>) -> std::io::Result<()> {
    loop {
        let next = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok(Asked { id, request, .. }) = next else {
            return Ok(());
        };
        let seat = super::seats::Seat::take();
        let reply = super::answer(&request);
        drop(seat);
        let learned = if request.work.reads_the_file() {
            dialect::learned(&request.path())
        } else {
            Learned::default()
        };
        send(&Answer::Told { id, reply, learned })?;
    }
}
