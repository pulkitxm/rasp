use std::io::{BufRead as _, Error, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, ExitStatus};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use serde::{Deserialize, Serialize};

use super::dialect::{self, Learned, Named, Told};
use super::helper::{self, Outcome};
use crate::child::{Limits, Stopped};
use crate::fmt::stable::Settled;
use crate::tools::Found;

pub(crate) const HELPER: &str = "--sql-helper";
const NO_THREAD: u8 = 3;
const NO_SPACE: u8 = 4;

pub(super) fn why_silent(ended: ExitStatus) -> &'static str {
    match ended.code().and_then(|code| u8::try_from(code).ok()) {
        Some(NO_THREAD) => "its process cannot start a thread",
        Some(NO_SPACE) => "the limit on the address space leaves its process too little",
        _ => "its process gave no answer",
    }
}

pub(super) const READY: &str = concat!("rasp ", env!("CARGO_PKG_VERSION"), " reads SQL\n");
const ROOM_TO_WORK: usize = 64 << 20;
const OF_THE_NEXT: u64 = 128;
const OF_A_WORKER: u64 = 40;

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

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the function for Unix takes the units over"
    )]
    pub(super) fn path(units: Vec<Unit>) -> PathBuf {
        OsString::from_wide(&units).into()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Work {
    Warm,
    Digest,
    Settle,
    Fix,
    Lint {
        shown: String,
    },
    Keeps {
        formatted: String,
        after: String,
        dialect: Option<Named>,
    },
    Scope {
        files: Files,
        formats: bool,
        stdin: bool,
    },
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
    #[serde(default)]
    unsaved: bool,
    told: Told,
}

impl Request {
    pub(super) fn to_warm(&self) -> Self {
        Self {
            work: Work::Warm,
            path: Name::of(&self.path()),
            text: String::new(),
            unsaved: false,
            told: self.told.clone(),
        }
    }

    pub(super) fn path(&self) -> PathBuf {
        self.path.path()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply {
    Warm,
    Digest(u128),
    Text(String),
    Fixed {
        text: String,
        later: Option<String>,
        problems: usize,
    },
    Settled(Settled),
    Unparsed(String),
    Refused(String),
    Linted {
        found: Vec<Found>,
        unparsed: Option<String>,
        settings: Option<u128>,
    },
    Keeps(bool),
    Scoped(Vec<Verdict>),
    Failed(String),
    Crashed(String),
    #[serde(skip)]
    Stopped(Stopped),
}

#[derive(Serialize, Deserialize)]
pub(super) struct Asked<T> {
    pub(super) id: u64,
    pub(super) request: T,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Answer {
    Told {
        id: u64,
        reply: Reply,
        learned: Box<Learned>,
    },
    Panicked(String),
    Workers(usize),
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
    let unsaved = !matches!(work, Work::Digest) && rasp_write::is_held(path);
    let request = Request {
        work,
        path: Name::of(path),
        text: text.to_owned(),
        unsaved,
        told: dialect::told(),
    };
    if cfg!(test) {
        return super::answer(&request);
    }
    answer_apart(&request, limits)
        .unwrap_or_else(|reason| Reply::Crashed(format!("sqruff could not start: {reason}")))
}

impl Work {
    const fn chooses_a_dialect(&self) -> bool {
        matches!(self, Self::Settle | Self::Fix | Self::Lint { .. })
    }
}

fn take(request: &Request, reply: Reply, mut learned: Learned) -> Reply {
    for (path, reason) in learned.unread.drain(..) {
        crate::skipped::needed(&path.path(), &reason);
    }
    if request.work.chooses_a_dialect() {
        dialect::learn(&request.path(), learned);
    }
    reply
}

fn answer_apart(request: &Request, limits: Limits) -> Result<Reply, String> {
    loop {
        let shared = helper::shared()?;
        let outcome = shared.ask(request, limits);
        if let Outcome::Answered(reply, learned) = outcome {
            return Ok(take(request, reply, learned));
        }
        helper::replace(&shared);
        match outcome {
            Outcome::NeverStarted => {}
            Outcome::Stopped(stopped) if stopped.ran_out_of_time() => {
                return Ok(Reply::Stopped(stopped));
            }
            _ => break,
        }
    }
    let (outcome, ended) = helper::ask_alone(request, limits)?;
    let reason = match outcome {
        Outcome::Answered(reply, learned) => return Ok(take(request, reply, learned)),
        Outcome::Stopped(stopped) => return Ok(Reply::Stopped(stopped)),
        Outcome::Panicked(panic) => panic,
        Outcome::Ended | Outcome::NeverStarted => match ended {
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
        Err(error)
            if error.kind() == ErrorKind::OutOfMemory
                || rasp_write::is_lack_of_space(&error.to_string()) =>
        {
            ExitCode::from(NO_SPACE)
        }
        Err(error) if rasp_write::is_refused(&error) => ExitCode::from(NO_THREAD),
        Err(_) => ExitCode::FAILURE,
    }
}

fn find_room_to_work() -> Result<(), Error> {
    let mut room = Vec::<u8>::new();
    room.try_reserve_exact(ROOM_TO_WORK)?;
    drop(std::hint::black_box(room));
    Ok(())
}

fn answer_all() -> Result<(), Error> {
    let (requests, waiting) = mpsc::channel();
    let waiting = Arc::new(Mutex::new(waiting));
    let start_a_worker = |others: usize| {
        let waiting = Arc::clone(&waiting);
        rasp_write::has_space_for(1, rasp_write::stack::SMALLEST)?;
        if others > 0 {
            let of_all = u64::try_from(others).map_or(u64::MAX, |others| others * OF_A_WORKER);
            rasp_write::has_space_to_work("another thread that reads SQL", OF_THE_NEXT + of_all)?;
        }
        let worker = std::thread::Builder::new().stack_size(rasp_write::stack::SMALLEST);
        worker.spawn(move || answer_each(&waiting)).map(drop)
    };
    start_a_worker(0)?;
    find_room_to_work()?;
    let mut out = std::io::stdout();
    out.write_all(READY.as_bytes())?;
    out.flush()?;
    let (mut asked_before, mut workers) = (0, 1);
    let asked_for = crate::fmt::thread_count();
    let mut most = rasp_write::stack::threads_with_room(asked_for);
    if most < asked_for {
        send(&Answer::Workers(most))?;
    }
    for line in std::io::stdin().lock().lines() {
        let asked = serde_json::from_str(&line?)?;
        if workers < most && asked_before >= workers {
            if start_a_worker(workers).is_ok() {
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

fn answer_each(waiting: &Mutex<mpsc::Receiver<Asked<Request>>>) -> Result<(), Error> {
    loop {
        let next = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok(Asked { id, request }) = next else {
            return Ok(());
        };
        let seat = super::seats::Seat::take();
        dialect::follow(&request.told);
        if request.unsaved {
            rasp_write::hold(
                rasp_write::names_of(&request.path()),
                request.text.clone().into_bytes(),
            );
        }
        let reply = super::answer(&request);
        let learned = dialect::learned(&request.path());
        drop(seat);
        let learned = Box::new(learned);
        send(&Answer::Told { id, reply, learned })?;
    }
}
