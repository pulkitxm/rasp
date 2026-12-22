use std::io::{IsTerminal as _, Read as _, Seek as _, SeekFrom, Write as _};
use std::panic::PanicHookInfo;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;
use rasp_crash::{Crash, Earlier};
use serde::{Serialize, de::DeserializeOwned};

use crate::engine::{Problem, ToolFailure};

const STATE: &str = "RASP_CRASH_STATE";
const DETAILS: &str = "RASP_CRASH_DETAILS";
const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";
const LONGEST_REASON: usize = 200;

static ALONE: AtomicBool = AtomicBool::new(false);
static LEADING: AtomicBool = AtomicBool::new(false);
static CRASHED: Mutex<Vec<Crash>> = Mutex::new(Vec::new());

pub(crate) fn watch() {
    if let Some(earlier) = std::env::var(STATE).ok().and_then(|state| earlier(&state)) {
        rasp_crash::recall(earlier);
    }
    std::panic::set_hook(Box::new(crashed));
}

fn earlier(state: &str) -> Option<Earlier> {
    let (pid, path) = state.split_once(' ')?;
    if cfg!(unix) && pid.parse() != Ok(std::process::id()) {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    _ = file.read_to_string(&mut text).ok()?;
    drop(file);
    drop(std::fs::remove_file(path));
    serde_json::from_str(&text).ok()
}

pub(crate) fn runs_once() {
    ALONE.store(true, Ordering::Release);
}

fn crashed(info: &PanicHookInfo<'_>) {
    let work = rasp_crash::current();
    let reason = reason(info);
    if std::env::var_os(DETAILS).is_some_and(|value| !value.is_empty()) {
        let thread = std::thread::current();
        say(&format!(
            "rasp: thread {} {info}",
            thread.name().unwrap_or("without a name")
        ));
    }
    let again = work
        .as_ref()
        .is_some_and(|work| rasp_crash::left_out(work.engine, &work.path).is_some());
    let restarts = !ALONE.load(Ordering::Acquire)
        && !again
        && work.as_ref().is_some_and(|work| work.optional);
    if restarts && let Some(work) = &work {
        CRASHED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Crash {
                engine: work.engine.to_owned(),
                path: work.path.clone(),
                reason: reason.clone(),
            });
    }
    if LEADING.swap(true, Ordering::AcqRel) {
        loop {
            std::thread::park();
        }
    }
    let _written = rasp_write::wait_and_block();
    crate::child::end_all();
    #[cfg(feature = "python")]
    crate::ruff_capture::restore_stdout();
    if std::io::stderr().is_terminal() {
        drop(write!(std::io::stderr().lock(), "\r\x1b[K"));
    }
    let stuck = if restarts {
        restart().map_or_else(
            |error| format!(", and rasp cannot start again without it: {error}"),
            |()| String::new(),
        )
    } else {
        String::new()
    };
    let place = work.map_or_else(
        || {
            info.location()
                .map_or_else(String::new, |at| format!("rasp crashed at {at}"))
        },
        |work| format!("{} crashed on {}", work.engine, shown(&work.path)),
    );
    say(&format!(
        "rasp: {place}: {reason}{stuck}; please report it at {ISSUES}"
    ));
    end(2);
}

#[expect(
    clippy::exit,
    reason = "a crashed thread cannot return, and its locks may block every other way out"
)]
fn end(code: i32) -> ! {
    std::process::exit(code)
}

fn say(line: &str) {
    drop(writeln!(std::io::stderr().lock(), "{line}"));
}

fn shown(path: &Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn reason(info: &PanicHookInfo<'_>) -> String {
    let text = info.payload_as_str().unwrap_or("it gave no reason");
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() > LONGEST_REASON {
        let cut: String = line.chars().take(LONGEST_REASON).collect();
        format!("{cut}...")
    } else {
        line.to_owned()
    }
}

fn restart() -> Result<()> {
    let mut crashes = rasp_crash::crashes().to_vec();
    for crash in CRASHED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
    {
        if !crashes
            .iter()
            .any(|known| (&known.engine, &known.path) == (&crash.engine, &crash.path))
        {
            crashes.push(crash);
        }
    }
    let mut file = tempfile::Builder::new().prefix("rasp-crash-").tempfile()?;
    serde_json::to_writer(
        &mut file,
        &Earlier {
            crashes,
            kept: rasp_crash::all_kept(),
        },
    )?;
    file.flush()?;
    _ = file.seek(SeekFrom::Start(0))?;
    let path = file.into_temp_path().keep()?;
    let state = format!("{} {}", std::process::id(), path.display());
    let mut command = Command::new(this_program()?);
    _ = command
        .args(std::env::args_os().skip(1))
        .env(STATE, state);
    let error = replace_with(&mut command);
    drop(std::fs::remove_file(&path));
    Err(error.into())
}

fn this_program() -> std::io::Result<std::path::PathBuf> {
    let running = Path::new("/proc/self/exe");
    if cfg!(target_os = "linux") && running.exists() {
        return Ok(running.to_path_buf());
    }
    std::env::current_exe()
}

#[cfg(unix)]
fn replace_with(command: &mut Command) -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    if let Some(name) = std::env::args_os().next() {
        _ = command.arg0(name);
    }
    command.exec()
}

#[cfg(not(unix))]
fn replace_with(command: &mut Command) -> std::io::Error {
    match command.status() {
        Ok(status) => end(status.code().unwrap_or(2)),
        Err(error) => error,
    }
}

const SECTION: &str = "section";

pub(crate) fn once<T: Serialize + DeserializeOwned>(
    name: &str,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if let Some(done) =
        rasp_crash::kept(SECTION, Path::new(name)).and_then(|kept| serde_json::from_str(kept).ok())
    {
        return Ok(done);
    }
    let done = work()?;
    std::io::stdout().flush()?;
    rasp_crash::keep(SECTION, Path::new(name), serde_json::to_string(&done)?);
    Ok(done)
}

pub(crate) fn first_time(what: &'static str, path: &Path) -> bool {
    let first = rasp_crash::kept(what, path).is_none();
    if first {
        rasp_crash::keep(what, path, String::new());
    }
    first
}

fn line(crash: &Crash) -> String {
    format!(
        "{} crashed on {}, so it left that file out: {}",
        crash.engine,
        shown(&crash.path),
        crash.reason
    )
}

fn stopped_line(engine: &str) -> String {
    format!(
        "{engine} crashed on {} files, so it was stopped and checked nothing",
        rasp_crash::ENGINE_LIMIT
    )
}

pub(crate) fn failures() -> impl Iterator<Item = ToolFailure> {
    let files = rasp_crash::untold().into_iter().map(|crash| ToolFailure {
        tool: crash.engine.clone(),
        problem: Problem::FileFailed,
        message: line(crash),
    });
    let engines = rasp_crash::stopped().iter().map(|engine| ToolFailure {
        tool: engine.clone(),
        problem: Problem::Failed,
        message: stopped_line(engine),
    });
    files.chain(engines)
}

pub(crate) fn settle(code: ExitCode) -> ExitCode {
    if rasp_crash::crashes().is_empty() {
        return code;
    }
    for crash in rasp_crash::untold() {
        say(&format!("rasp: {}", line(crash)));
    }
    for engine in rasp_crash::stopped() {
        say(&format!("rasp: {}", stopped_line(engine)));
    }
    say(&format!("rasp: please report crashes at {ISSUES}"));
    ExitCode::from(2)
}
