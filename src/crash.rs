use std::io::{IsTerminal as _, Write as _};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, RwLockWriteGuard};

use anyhow::Result;
use rasp_crash::{Crash, Earlier};
use serde::{Serialize, de::DeserializeOwned};

use crate::engine::{Problem, ToolFailure};

const STATE: &str = "RASP_CRASH_STATE";
const RESTARTED: &str = "RASP_CRASH_RESTARTED";
const DETAILS: &str = "RASP_CRASH_DETAILS";
const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";
const LONGEST_REASON: usize = 200;

static RESTARTS: AtomicBool = AtomicBool::new(false);
static STUCK: AtomicBool = AtomicBool::new(false);
static LEADING: AtomicBool = AtomicBool::new(false);
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CRASHED: Mutex<Vec<Crash>> = Mutex::new(Vec::new());

pub(crate) fn watch() {
    if std::env::var(RESTARTED).is_ok_and(|by| cfg!(not(unix)) || by == process()) {
        match std::env::var_os(STATE).and_then(|path| earlier(Path::new(&path))) {
            Some(earlier) => rasp_crash::recall(earlier),
            None => STUCK.store(true, Ordering::Release),
        }
        crate::child::release_signals();
    }
    std::panic::set_hook(Box::new(crashed));
}

fn process() -> String {
    std::process::id().to_string()
}

fn earlier(path: &Path) -> Option<Earlier> {
    let text = std::fs::read_to_string(path).ok()?;
    drop(std::fs::remove_file(path));
    serde_json::from_str(&text).ok()
}

pub(crate) fn folder() -> std::io::Result<tempfile::TempDir> {
    let folder = tempfile::tempdir()?;
    FOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(folder.path().to_path_buf());
    Ok(folder)
}

pub(crate) fn may_restart(may: bool) {
    RESTARTS.store(may, Ordering::Release);
}

fn remove_folders() {
    for folder in FOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
    {
        drop(std::fs::remove_dir_all(folder));
    }
}

fn crashed(info: &PanicHookInfo<'_>) {
    let work = rasp_crash::current();
    let reason = reason(info);
    if std::env::var_os(DETAILS).is_some_and(|value| !value.is_empty()) {
        let thread = std::thread::current();
        let place = work.as_ref().map_or_else(String::new, |work| {
            format!("{} crashed on {}, ", work.engine, shown(&work.path))
        });
        say(&format!(
            "rasp: {place}thread {} {info}",
            thread.name().unwrap_or("without a name")
        ));
    }
    let again = work
        .as_ref()
        .is_some_and(|work| rasp_crash::left_out(work.engine, &work.path).is_some());
    let restarts = RESTARTS.load(Ordering::Acquire)
        && !STUCK.load(Ordering::Acquire)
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
        stay_here();
    }
    crate::child::hold_signals();
    let written = rasp_write::wait_and_block();
    crate::child::end_all();
    remove_folders();
    #[cfg(feature = "python")]
    crate::ruff_capture::restore_stdout();
    if std::io::stderr().is_terminal() {
        drop(write!(std::io::stderr().lock(), "\r\x1b[K"));
    }
    let stuck = if restarts {
        restart(written).map_or_else(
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

fn stay_here() -> ! {
    loop {
        std::thread::park();
    }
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

fn restart(written: RwLockWriteGuard<'_, ()>) -> Result<()> {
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
    let mut file = state_file()?;
    serde_json::to_writer(
        &mut file,
        &Earlier {
            crashes,
            kept: rasp_crash::all_kept(),
        },
    )?;
    file.flush()?;
    let path = file.into_temp_path().keep()?;
    let mut command = Command::new(this_program()?);
    _ = command
        .args(std::env::args_os().skip(1))
        .env(STATE, &path)
        .env(RESTARTED, process());
    if crate::child::interrupted() {
        drop(std::fs::remove_file(&path));
        drop(written);
        stay_here();
    }
    let error = replace_with(&mut command);
    drop(std::fs::remove_file(&path));
    Err(error.into())
}

fn state_file() -> std::io::Result<tempfile::NamedTempFile> {
    let create = |folder: &Path| {
        tempfile::Builder::new()
            .prefix("rasp-crash-")
            .tempfile_in(folder)
    };
    create(&std::env::temp_dir()).or_else(|error| {
        ["/tmp", "/var/tmp", "/dev/shm"]
            .iter()
            .find_map(|folder| create(Path::new(folder)).ok())
            .ok_or(error)
    })
}

fn this_program() -> std::io::Result<PathBuf> {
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
        Ok(status) => {
            remove_folders();
            end(status.code().unwrap_or(2))
        }
        Err(error) => error,
    }
}

const SECTION: &str = "section";

pub(crate) fn once<T: Serialize + DeserializeOwned>(
    name: &str,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if let Some(done) = done(name) {
        return Ok(done);
    }
    let result = work()?;
    finish(name, &result);
    Ok(result)
}

pub(crate) fn done<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(rasp_crash::kept(SECTION, Path::new(name))?).ok()
}

pub(crate) fn finish<T: Serialize>(name: &str, result: &T) {
    drop(std::io::stdout().flush());
    rasp_crash::keep_told();
    if let Ok(result) = serde_json::to_string(result) {
        rasp_crash::keep(SECTION, Path::new(name), result);
    }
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
    let crashes = rasp_crash::crashes()
        .iter()
        .filter(|crash| crash.engine == engine)
        .count();
    format!("{engine} crashed on {crashes} files, so it was stopped and did not finish the others")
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
    say(&format!(
        "rasp: please report this at {ISSUES}; {DETAILS}=1 shows where it crashed"
    ));
    ExitCode::from(2)
}
