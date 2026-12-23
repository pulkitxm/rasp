use std::io::{BufRead as _, BufReader, Error, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ExitCode, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use rasp_java::token::SyntaxError;
use serde::{Deserialize, Serialize};

use super::Found;
use super::java::{self, JavaFormat, JavaLint, Rules, Style};
use crate::child::Limits;
use crate::process_tree::ProcessTree;

pub(crate) const HELPER: &str = "--java-helper";

const TICK: Duration = Duration::from_millis(10);

const PATIENCE: Duration = Duration::from_secs(2);

const LARGE_TEXT: usize = 256 * 1024;

const DEEP_STACK: usize = 4 * crate::fmt::STACK_SIZE;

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
enum Request {
    Format {
        options: JavaFormat,
        style: Style,
        text: String,
    },
    Lint {
        root: Vec<native::Unit>,
        file: Vec<native::Unit>,
        options: JavaLint,
        is_first: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
enum Reply {
    Formatted(String),
    Unformatted { offset: u32, message: String },
    Found(Vec<Found>),
    Failed(String),
}

pub(super) enum Checked {
    Done(Vec<Found>),
    Failed(String),
    Stopped(String),
}

struct Helper {
    process: ProcessTree,
    requests: ChildStdin,
    replies: Receiver<String>,
}

static IDLE: Mutex<Vec<Helper>> = Mutex::new(Vec::new());

fn idle() -> std::sync::MutexGuard<'static, Vec<Helper>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Helper {
    fn start() -> std::io::Result<Self> {
        let mut command = crate::child::rasp_for_all_threads()?;
        _ = command
            .arg(HELPER)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut process = crate::tools::managed::spawn(&mut command)?;
        let Some((requests, output)) = process.take_stdin().zip(process.take_stdout()) else {
            process.kill();
            return Err(Error::other("its pipes are missing"));
        };
        let (read, replies) = mpsc::channel();
        drop(std::thread::Builder::new().spawn(move || {
            for line in BufReader::new(output).lines() {
                if line.map(|line| read.send(line)).is_err() {
                    break;
                }
            }
        })?);
        Ok(Self {
            process,
            requests,
            replies,
        })
    }

    fn ask(&mut self, tool: &str, request: &str, limits: Limits) -> Result<Reply, String> {
        let started = Instant::now();
        let mut measured = started;
        let sent = writeln!(self.requests, "{request}").and_then(|()| self.requests.flush());
        if sent.is_err() {
            return Err(self.crashed(tool, None));
        }
        loop {
            match self.replies.recv_timeout(TICK) {
                Ok(line) => {
                    return match serde_json::from_str::<Result<Reply, String>>(&line) {
                        Ok(Ok(reply)) => Ok(reply),
                        Ok(Err(panic)) => Err(self.crashed(tool, Some(&panic))),
                        Err(_) => Err(self.crashed(tool, None)),
                    };
                }
                Err(RecvTimeoutError::Timeout) => {
                    let leader = self.process.id();
                    if let Some(stopped) = limits.exceeded(tool, started, &mut measured, leader) {
                        self.process.kill();
                        return Err(stopped.to_string());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.crashed(tool, None)),
            }
        }
    }

    fn crashed(&mut self, tool: &str, panic: Option<&str>) -> String {
        let asked = Instant::now();
        let mut status = None;
        while status.is_none() && asked.elapsed() < PATIENCE {
            status = self.process.try_wait().ok().flatten();
            std::thread::sleep(Duration::from_millis(1));
        }
        self.process.kill();
        let how = panic.map(str::to_owned).or_else(|| {
            status.map(|status| format!("it ended with {status}"))
        });
        how.map_or_else(
            || format!("{tool} crashed"),
            |how| format!("{tool} crashed: {}", how.trim_end_matches('.')),
        )
    }
}

fn ask(tool: &str, request: &Request) -> Result<Reply, String> {
    let line = serde_json::to_string(request).map_err(|error| error.to_string())?;
    let used = idle().pop();
    let mut helper = match used {
        Some(helper) => helper,
        None => Helper::start().map_err(|error| format!("{tool} could not start: {error}"))?,
    };
    let reply = helper.ask(tool, &line, Limits::per_file(1))?;
    if line.len() > LARGE_TEXT {
        helper.process.kill();
    } else {
        idle().push(helper);
    }
    Ok(reply)
}

pub(super) fn format(
    text: &str,
    options: &JavaFormat,
    style: Style,
) -> Result<Result<String, SyntaxError>> {
    let request = Request::Format {
        options: options.clone(),
        style,
        text: text.to_owned(),
    };
    let reply = if cfg!(test) {
        crate::fmt::on_large_stacks(|| answer(&request, &mut None))?
    } else {
        ask("the Java formatter", &request).map_err(|reason| anyhow!("{reason}"))?
    };
    match reply {
        Reply::Formatted(formatted) => Ok(Ok(formatted)),
        Reply::Unformatted { offset, message } => Ok(Err(SyntaxError { offset, message })),
        Reply::Failed(reason) => Err(anyhow!("{reason}")),
        Reply::Found(_) => Err(anyhow!("the Java formatter answered out of turn")),
    }
}

pub(super) fn check(
    root: &Path,
    file: &Path,
    options: &JavaLint,
    rules: &Rules,
    is_first: bool,
) -> Checked {
    let reply = if cfg!(test) {
        Ok(checked(java::check(root, file, rules, is_first)))
    } else {
        let request = Request::Lint {
            root: native::units(root),
            file: native::units(file),
            options: options.clone(),
            is_first,
        };
        ask("the Java linter", &request)
    };
    match reply {
        Ok(Reply::Found(found)) => Checked::Done(found),
        Ok(Reply::Failed(reason)) => Checked::Failed(reason),
        Ok(Reply::Formatted(_) | Reply::Unformatted { .. }) => {
            Checked::Stopped("the Java linter answered out of turn".to_owned())
        }
        Err(reason) => Checked::Stopped(reason),
    }
}

fn checked(found: Result<Vec<Found>>) -> Reply {
    found.map_or_else(|error| Reply::Failed(error.to_string()), Reply::Found)
}

type Loaded = Option<(String, Rules)>;

fn answer(request: &Request, loaded: &mut Loaded) -> Reply {
    match request {
        Request::Format {
            options,
            style,
            text,
        } => match rasp_java::format(text, &options.options(*style)) {
            Ok(formatted) => Reply::Formatted(formatted),
            Err(error) => Reply::Unformatted {
                offset: error.offset,
                message: error.message,
            },
        },
        Request::Lint {
            root,
            file,
            options,
            is_first,
        } => {
            let root: PathBuf = native::path(root.clone());
            let file = native::path(file.clone());
            let key = format!("{root:?} {options:?}");
            let rules = match loaded.take().filter(|(known, _)| *known == key) {
                Some(kept) => kept,
                None => match java::built_in_rules(&root, options) {
                    Ok(rules) => (key, rules),
                    Err(error) => return Reply::Failed(format!("{error:#}")),
                },
            };
            let (_, rules) = loaded.insert(rules);
            checked(java::check(&root, &file, rules, *is_first))
        }
    }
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
        .stack_size(stack_size())
        .spawn(move || {
            let _working = working;
            work(received)
        });
    if reader.is_err() || worker.is_err() || ended.recv().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn stack_size() -> usize {
    let deep = std::thread::Builder::new()
        .stack_size(DEEP_STACK)
        .spawn(|| ());
    if deep.is_ok_and(|probe| probe.join().is_ok()) {
        DEEP_STACK
    } else {
        crate::fmt::STACK_SIZE
    }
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

fn work(requests: Receiver<String>) -> Result<(), Error> {
    let mut loaded = None;
    for line in requests {
        send(&Ok(answer(&serde_json::from_str(&line)?, &mut loaded)))?;
    }
    Ok(())
}
