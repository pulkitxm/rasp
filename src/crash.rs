use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::io::{IsTerminal as _, Write as _};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, RwLockWriteGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use rasp_crash::{Crash, Earlier, Kept};
use rustc_hash::FxHashSet;
use serde::{Deserialize as _, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::engine::{Problem, ToolFailure};
use crate::skipped::shown;

const STATE: &str = "RASP_CRASH_STATE";
const STATE_PREFIX: &str = "rasp-crash-";
const STATE_FILE: &str = "state.json";
const LEFT: &str = "left";
const RESTARTED: &str = "RASP_CRASH_RESTARTED";
const DETAILS: &str = "RASP_CRASH_DETAILS";
const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";
const UPDATED: &str = "updated";
const FIXED: &str = "fixed problems";
const OF_TOOLS: &str = "updated by a tool";
const LONGEST_REASON: usize = 200;
const LONGEST_PRINT: Duration = Duration::from_secs(5);
const LONGEST_WRITE: Duration = Duration::from_secs(10);

static RESTARTS: AtomicBool = AtomicBool::new(false);
static STUCK: AtomicBool = AtomicBool::new(false);
static LEADING: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);
static LET_GO: AtomicBool = AtomicBool::new(false);
static ANSWERED: AtomicBool = AtomicBool::new(false);
static UNNAMED: AtomicBool = AtomicBool::new(false);
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CRASHED: Mutex<Vec<Crash>> = Mutex::new(Vec::new());

pub(crate) fn watch() {
    if started_again() {
        #[cfg(unix)]
        crate::process_tree::forget_the_ended();
        match std::env::var_os(STATE).and_then(|path| earlier(Path::new(&path))) {
            Some(earlier) => {
                for kept in earlier.kept.iter().filter(|kept| kept.what == FIXED) {
                    rasp_write::note_fixed(&kept.path, kept.value.parse().unwrap_or_default());
                }
                rasp_crash::recall(earlier);
            }
            None => STUCK.store(true, Ordering::Release),
        }
        crate::child::watch_signals();
        crate::child::let_signals_through();
    }
    if cfg!(panic = "abort") {
        rasp_crash::end_on_a_panic();
    }
    std::panic::set_hook(Box::new(crashed));
    #[cfg(feature = "python")]
    ruff::place_panic_hook();
    #[cfg(feature = "js")]
    crate::fmt::place_panic_hook();
}

pub(crate) fn forget_restarts(command: &mut Command) {
    _ = command.env_remove(RESTARTED).env_remove(STATE);
}

fn started_again() -> bool {
    let by = std::env::var(RESTARTED).ok().and_then(|by| by.parse().ok());
    by.is_some_and(|by: u32| {
        std::env::var_os(STATE).is_some() && started_by().is_none_or(|parent| parent == by)
    })
}

#[cfg(unix)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the other systems may not know which process it was"
)]
fn started_by() -> Option<u32> {
    Some(std::process::id())
}

#[cfg(not(unix))]
fn started_by() -> Option<u32> {
    let this = sysinfo::get_current_pid().ok()?;
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[this]),
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    Some(system.process(this)?.parent()?.as_u32())
}

fn earlier(folder: &Path) -> Option<Earlier> {
    if !folder.file_name()?.to_str()?.starts_with(STATE_PREFIX) {
        return None;
    }
    crate::child::end_by_noted_signal(folder);
    let text = std::fs::read(folder.join(STATE_FILE)).ok()?;
    remove_state(folder);
    let state: Value = serde_json::from_slice(&text).ok()?;
    let left = state
        .get(LEFT)
        .and_then(|left| Vec::<PathBuf>::deserialize(left).ok())
        .unwrap_or_default();
    remove_all(
        &left
            .into_iter()
            .filter(|path| is_temporary(path))
            .collect::<Vec<_>>(),
    );
    Earlier::from_json(&state)
}

pub(crate) fn remove_state(folder: &Path) {
    drop(std::fs::remove_file(folder.join(STATE_FILE)));
    drop(std::fs::remove_dir(folder));
}

pub(crate) fn folder() -> std::io::Result<tempfile::TempDir> {
    note(&FOLDERS, crate::child::private_temp_folder, |folder| {
        folder.path()
    })
}

pub(crate) fn file() -> std::io::Result<tempfile::NamedTempFile> {
    note(&FILES, tempfile::NamedTempFile::new, |file| file.path())
}

fn note<T>(
    paths: &Mutex<Vec<PathBuf>>,
    make: impl FnOnce() -> std::io::Result<T>,
    path: impl FnOnce(&T) -> &Path,
) -> std::io::Result<T> {
    let mut paths = paths.lock().unwrap_or_else(PoisonError::into_inner);
    if crate::child::rasp_ends() {
        drop(paths);
        stay_here();
    }
    let temporary = make()?;
    paths.push(path(&temporary).to_path_buf());
    drop(paths);
    Ok(temporary)
}

pub(crate) fn may_restart(may: bool) {
    RESTARTS.store(may, Ordering::Release);
}

fn temporary() -> Vec<PathBuf> {
    let noted = [&FOLDERS, &FILES]
        .map(|paths| paths.lock().unwrap_or_else(PoisonError::into_inner).clone());
    noted.concat()
}

pub(crate) fn remove_temporary() {
    remove_all(&temporary());
}

fn remove_all(paths: &[PathBuf]) {
    for path in paths {
        if path.is_dir() {
            drop(std::fs::remove_dir_all(path));
        } else {
            drop(std::fs::remove_file(path));
        }
    }
}

fn is_temporary(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.starts_with(".tmp"))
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
    crate::child::watch_signals();
    let quiet = restarts.then(stop_printing).flatten();
    rasp_crash::stop_working();
    let idle = crate::child::stop_starting();
    let written = rasp_write::block_within(LONGEST_WRITE);
    crate::progress::stop();
    crate::child::end_all(idle.is_some(), written.as_ref());
    remove_temporary();
    if std::io::stderr().is_terminal() {
        drop(write!(std::io::stderr().lock(), "\r\x1b[K"));
    }
    let stuck = if !restarts {
        String::new()
    } else if quiet.is_none() {
        ", and rasp cannot start again without it: something else is still printing".to_owned()
    } else if let Some(written) = written {
        restart(written).map_or_else(
            |error| format!(", and rasp cannot start again without it: {error}"),
            |()| String::new(),
        )
    } else {
        ", and rasp cannot start again without it: something else is still writing".to_owned()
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
    for crash in rasp_crash::untold() {
        say(&format!("rasp: {}", line(crash)));
    }
    if let Some(holder) = quiet {
        LET_GO.store(true, Ordering::Release);
        holder.thread().unpark();
        drop(holder.join());
    }
    remove_temporary();
    end(2, idle);
}

fn stop_printing() -> Option<JoinHandle<()>> {
    let holder = std::thread::Builder::new()
        .name("rasp-stdout".to_owned())
        .spawn(hold_stdout)
        .ok()?;
    let asked = Instant::now();
    while !HELD.load(Ordering::Acquire) {
        if asked.elapsed() >= LONGEST_PRINT {
            LET_GO.store(true, Ordering::Release);
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Some(holder)
}

fn hold_stdout() {
    let _out = std::io::stdout().lock();
    HELD.store(true, Ordering::Release);
    while !LET_GO.load(Ordering::Acquire) {
        std::thread::park();
    }
}

pub(crate) fn stay_here() -> ! {
    loop {
        std::thread::park();
    }
}

#[expect(
    clippy::exit,
    reason = "a crashed thread cannot return, and its locks may block every other way out"
)]
fn end(code: i32, _blocked: impl Sized) -> ! {
    std::process::exit(code)
}

fn say(line: &str) {
    drop(writeln!(rasp_write::stderr().lock(), "{line}"));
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
    let written = std::mem::ManuallyDrop::new(written);
    let mut crashes = rasp_crash::crashes().to_vec();
    for crash in CRASHED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
    {
        if !crashes.iter().any(|known| {
            known.engine == crash.engine && rasp_crash::same_file(&known.path, &crash.path)
        }) {
            crashes.push(crash);
        }
    }
    let kept = if rasp_write::is_previewing() {
        Vec::new()
    } else {
        everything_done()
    };
    let earlier = Earlier { crashes, kept };
    let mut state = earlier.to_json();
    let mut left = temporary();
    left.extend(crate::child::scratch());
    left.retain(|path| path.to_str().is_some());
    if let Some(state) = state.as_object_mut() {
        drop(state.insert(LEFT.to_owned(), json!(left)));
    }
    let folder = save(state.to_string().as_bytes())?;
    let mut command = Command::new(this_program()?);
    _ = command
        .args(std::env::args_os().skip(1))
        .env(STATE, folder.path())
        .env(RESTARTED, std::process::id().to_string());
    crate::child::hold_signals();
    if crate::child::interrupted() {
        drop(folder);
        drop(std::mem::ManuallyDrop::into_inner(written));
        stay_here();
    }
    let error = replace_with(&mut command, folder.path());
    crate::child::let_signals_through();
    Err(error.into())
}

fn everything_done() -> Vec<Kept> {
    let mut kept = rasp_crash::all_kept();
    kept.retain(|kept| kept.what != FIXED);
    let keep = |what: &str, path, value| Kept {
        what: what.to_owned(),
        path,
        value,
    };
    let updated = rasp_write::updated_files().into_iter();
    kept.extend(updated.map(|path| keep(UPDATED, path, String::new())));
    let fixed = rasp_write::fixed_so_far().into_iter();
    kept.extend(fixed.map(|(path, problems)| keep(FIXED, path, problems.to_string())));
    kept
}

fn save(state: &[u8]) -> std::io::Result<tempfile::TempDir> {
    let save_in = |place: &Path| {
        let folder = tempfile::Builder::new()
            .prefix(STATE_PREFIX)
            .tempdir_in(place)?;
        if !crate::child::note_signals_in(folder.path()) {
            return Err(std::io::Error::other("rasp cannot watch for signals"));
        }
        std::fs::write(folder.path().join(STATE_FILE), state)?;
        Ok(folder)
    };
    save_in(&std::env::temp_dir()).or_else(|error| {
        ["/tmp", "/var/tmp", "/dev/shm"]
            .iter()
            .find_map(|folder| save_in(Path::new(folder)).ok())
            .ok_or(error)
    })
}

#[cfg(target_os = "linux")]
fn this_program() -> std::io::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let named = std::env::current_exe();
    let running = Path::new("/proc/self/exe");
    let file = |path: &Path| std::fs::metadata(path).map(|file| (file.dev(), file.ino()));
    let Ok(this) = file(running) else {
        return named;
    };
    Ok(named
        .ok()
        .filter(|named| file(named).is_ok_and(|named| named == this))
        .unwrap_or_else(|| running.to_path_buf()))
}

#[cfg(not(target_os = "linux"))]
fn this_program() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

#[cfg(unix)]
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "the other systems start the command"
)]
fn replace_with(command: &mut Command, _: &Path) -> std::io::Error {
    match execute(command) {
        Ok(never) => match never {},
        Err(error) => error,
    }
}

#[cfg(unix)]
fn execute(command: &Command) -> std::io::Result<std::convert::Infallible> {
    use std::ffi::{CString, OsString};
    use std::os::unix::ffi::OsStrExt as _;
    let program = command.get_program();
    let name = std::env::args_os().next();
    let arguments = std::iter::once(name.as_deref().unwrap_or(program))
        .chain(command.get_args())
        .map(|argument| CString::new(argument.as_bytes()))
        .collect::<Result<Vec<_>, _>>()?;
    let own = |name: &OsStr| command.get_envs().any(|(set, _)| set == name);
    let inherited = std::env::vars_os().filter(|(name, _)| !own(name));
    let added = command
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())));
    let variables = inherited
        .chain(added)
        .map(|(mut name, value): (OsString, OsString)| {
            name.push("=");
            name.push(value);
            CString::new(name.as_bytes())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let program = CString::new(program.as_bytes())?;
    nix::unistd::execve(&program, &arguments, &variables).map_err(Into::into)
}

#[cfg(not(unix))]
fn replace_with(command: &mut Command, state: &Path) -> std::io::Error {
    let ended = crate::process_tree::ProcessTree::foreground(command)
        .and_then(|mut restarted| restarted.wait());
    match ended {
        Ok(status) => {
            remove_state(state);
            remove_temporary();
            end(status.code().unwrap_or(2), ())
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
    let kept = rasp_crash::kept(SECTION, Path::new(name))?;
    let (result, noted, left) = serde_json::from_str(kept).ok()?;
    crate::skipped::note_again(noted);
    crate::keep::note_again(left);
    Some(result)
}

pub(crate) fn finish<T: Serialize>(name: &str, result: &T) {
    drop(rasp_write::stdout().flush());
    rasp_crash::keep_told();
    let noted = (result, crate::skipped::noted(), crate::keep::noted());
    if let Ok(result) = serde_json::to_string(&noted) {
        rasp_crash::keep(SECTION, Path::new(name), result);
    }
}

pub(crate) fn updated_files() -> BTreeSet<PathBuf> {
    let mut files = rasp_write::updated_files();
    if !rasp_crash::crashes().is_empty() {
        let kept = rasp_crash::all_kept().into_iter();
        files.extend(
            kept.filter(|kept| kept.what == UPDATED)
                .map(|kept| kept.path),
        );
    }
    files
}

pub(crate) fn files_of_tools() -> BTreeSet<PathBuf> {
    let mut files = updated_files();
    if first_time("the tools are done", Path::new("")) {
        for file in &files {
            rasp_crash::keep(OF_TOOLS, file, String::new());
        }
    } else {
        let now = rasp_write::updated_files();
        files.retain(|file| now.contains(file) || rasp_crash::kept(OF_TOOLS, file).is_some());
    }
    files
}

pub(crate) fn say_once(line: &str) {
    if first_time("said", Path::new(line)) {
        say(line);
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
    let what = if crash.path.is_dir() {
        "folder"
    } else {
        "file"
    };
    format!(
        "{} crashed on {}, so it left that {what} out: {}",
        crash.engine,
        shown(&crash.path),
        crash.reason
    )
}

fn stopped_line(engine: &str) -> String {
    format!(
        "{engine} crashed on {}, so it was stopped and did not finish the others",
        crate::style::plural(rasp_crash::crashes_of(engine), "file")
    )
}

pub(crate) fn was_read(engine: &str, file: &Path) -> bool {
    !rasp_crash::crashed(file) && rasp_crash::left_out(engine, file).is_none()
}

pub(crate) fn without_crashes(files: &FxHashSet<OsString>) -> usize {
    if rasp_crash::crashes().is_empty() {
        return files.len();
    }
    files
        .iter()
        .map(Path::new)
        .filter(|file| {
            let engine = if crate::python::is_python(file) {
                "ruff"
            } else {
                "oxlint"
            };
            crate::tools::linter(file).is_some() || was_read(engine, file)
        })
        .count()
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

pub(crate) fn name_every_file(is_silent: bool) {
    UNNAMED.store(is_silent, Ordering::Release);
}

pub(crate) fn settle(code: ExitCode) -> ExitCode {
    if rasp_crash::crashes().is_empty() {
        return code;
    }
    let unnamed = if UNNAMED.load(Ordering::Acquire) {
        rasp_crash::crashes().iter().collect()
    } else {
        rasp_crash::untold()
    };
    for crash in unnamed {
        say(&format!("rasp: {}", line(crash)));
    }
    for engine in rasp_crash::stopped() {
        say(&format!("rasp: {}", stopped_line(engine)));
    }
    say(&format!(
        "rasp: please report this at {ISSUES}; {DETAILS}=1 shows where it crashed"
    ));
    if ANSWERED.load(Ordering::Acquire) {
        code
    } else {
        ExitCode::from(2)
    }
}

pub(crate) fn tell_in_answer() -> Option<String> {
    ANSWERED.store(true, Ordering::Release);
    let files = rasp_crash::untold().into_iter().map(|crash| {
        rasp_crash::tell(&crash.engine, &crash.path);
        line(crash)
    });
    let lines: Vec<String> = files
        .chain(
            rasp_crash::stopped()
                .iter()
                .map(|engine| stopped_line(engine)),
        )
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}
