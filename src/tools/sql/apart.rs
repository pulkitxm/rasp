use std::io::{BufRead as _, BufReader, Error, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, ExitCode, Stdio};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::tools::Found;

pub(crate) const HELPER: &str = "--sql-helper";
const READY: &str = "ready\n";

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
    Format,
    Fix,
    Lint { shown: String },
    Keeps { after: String },
    Scope { files: Files, stdin: bool },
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
    Text(String),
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

struct Helper {
    process: Child,
    requests: ChildStdin,
    replies: BufReader<ChildStdout>,
}

static IDLE: Mutex<Vec<Helper>> = Mutex::new(Vec::new());
static STARTING: Mutex<()> = Mutex::new(());
const PATIENCE: Duration = Duration::from_secs(2);

fn idle() -> std::sync::MutexGuard<'static, Vec<Helper>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Helper {
    fn start() -> Option<Self> {
        let one_at_a_time = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut process = crate::child::rasp_for_all_threads()
            .ok()?
            .arg(HELPER)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        drop(one_at_a_time);
        let requests = process.stdin.take()?;
        let replies = BufReader::new(process.stdout.take()?);
        let mut helper = Self {
            process,
            requests,
            replies,
        };
        let mut greeting = String::new();
        let greeted = helper.replies.read_line(&mut greeting).is_ok();
        if greeted && greeting == READY {
            return Some(helper);
        }
        drop(helper.end());
        None
    }

    fn ask(&mut self, request: &str) -> Result<Result<Reply, String>, Error> {
        self.requests.write_all(request.as_bytes())?;
        self.requests.write_all(b"\n")?;
        self.requests.flush()?;
        let mut line = String::new();
        _ = self.replies.read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }

    fn close(self) -> Child {
        self.process
    }

    fn end(self) -> String {
        wait(self.close(), Instant::now() + PATIENCE)
    }
}

fn wait(mut process: Child, deadline: Instant) -> String {
    while Instant::now() < deadline && matches!(process.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(process.kill());
    process.wait().map_or_else(
        |error| error.to_string(),
        |status| format!("it ended with {status}"),
    )
}

pub(crate) fn end_helpers() {
    let helpers = std::mem::take(&mut *idle());
    let closed: Vec<Child> = helpers.into_iter().map(Helper::close).collect();
    let deadline = Instant::now() + PATIENCE;
    for process in closed {
        drop(wait(process, deadline));
    }
}

pub(super) fn run(work: Work, path: &Path, text: &str) -> Reply {
    let request = Request {
        work,
        path: native::units(path),
        text: text.to_owned(),
    };
    let line = if cfg!(test) {
        None
    } else {
        serde_json::to_string(&request).ok()
    };
    let Some(line) = line else {
        return super::answer(&request);
    };
    let used = idle().pop();
    if let Some(mut helper) = used {
        if let Ok(reply) = helper.ask(&line) {
            return finish(helper, reply);
        }
        drop(helper.end());
    }
    let Some(mut helper) = Helper::start() else {
        return super::answer(&request);
    };
    match helper.ask(&line) {
        Ok(reply) => finish(helper, reply),
        Err(_) => crashed(&helper.end()),
    }
}

fn finish(helper: Helper, reply: Result<Reply, String>) -> Reply {
    match reply {
        Ok(reply) => {
            idle().push(helper);
            reply
        }
        Err(panic) => {
            drop(helper.end());
            crashed(&panic)
        }
    }
}

fn crashed(reason: &str) -> Reply {
    Reply::Crashed(format!("sqruff crashed: {}", reason.trim_end_matches('.')))
}

fn send(reply: &Result<Reply, String>) -> Result<(), Error> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, reply)?;
    out.write_all(b"\n")?;
    out.flush()
}

pub(crate) fn serve() -> ExitCode {
    std::panic::set_hook(Box::new(|panic| {
        let reason = panic.payload_as_str().unwrap_or("no reason given");
        drop(send(&Err(reason.to_owned())));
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
        send(&Ok(super::answer(&serde_json::from_str(&line)?)))?;
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::BufReader;
    use std::process::{Command, Stdio};

    use super::Helper;

    #[test]
    fn a_helper_ends_by_itself_and_is_killed_only_when_it_hangs() {
        for (program, argument, expected) in
            [("cat", "-", "exit status: 0"), ("sleep", "60", "signal: 9")]
        {
            let mut process = Command::new(program)
                .arg(argument)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let requests = process.stdin.take().unwrap();
            let replies = BufReader::new(process.stdout.take().unwrap());
            let helper = Helper {
                process,
                requests,
                replies,
            };
            let end = helper.end();
            assert!(end.contains(expected), "{program}: {end}");
        }
    }
}
