mod watch;

use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::{IsTerminal as _, Write as _};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
#[cfg(unix)]
use std::sync::{Arc, LazyLock};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::Result;
use rasp_crash::{Crash, Earlier, Suspect, Work};
use serde::{Serialize, de::DeserializeOwned};

use crate::engine::{Problem, ToolFailure};

const STATE: &str = "RASP_CRASH_STATE";
const STATE_PREFIX: &str = "rasp-crash-";
const STATE_FILE: &str = "state.json";
const RESTARTED: &str = "RASP_CRASH_RESTARTED";
const DETAILS: &str = "RASP_CRASH_DETAILS";
const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";
const LONGEST_REASON: usize = 200;
const LONGEST_EXIT: u32 = 20;
const MOST_ROUNDS: usize = 5;
const OUT_OF_MEMORY: &str = "the memory ran out";
const ROOM_FOR_WATCHERS: u64 = 192 << 20;
const LONGEST_PRINT: Duration = Duration::from_secs(5);

static RESTARTS: AtomicBool = AtomicBool::new(false);
static STUCK: AtomicBool = AtomicBool::new(false);
static HOLDS_A_SIGNAL: AtomicBool = AtomicBool::new(false);
static LEADING: AtomicBool = AtomicBool::new(false);
static ANSWERED: AtomicBool = AtomicBool::new(false);
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static PRINTING: Mutex<Option<Sender<Hush>>> = Mutex::new(None);
static CRASHED: Mutex<Vec<Crash>> = Mutex::new(Vec::new());

pub(crate) fn watch() {
    if std::env::var(RESTARTED).is_ok_and(|by| cfg!(not(unix)) || by == process()) {
        end_soon(0);
        match std::env::var_os(STATE).and_then(|path| earlier(Path::new(&path))) {
            Some(earlier) => rasp_crash::recall(earlier),
            None => STUCK.store(true, Ordering::Release),
        }
    }
    std::panic::set_hook(Box::new(crashed));
    rasp_crash::before_first(|| {
        if !rasp_crash::has_room_for(ROOM_FOR_WATCHERS) {
            return;
        }
        #[cfg(unix)]
        drop(watch_the_alarm());
        watch_printing();
        watch::start();
    });
}

fn process() -> String {
    std::process::id().to_string()
}

fn earlier(folder: &Path) -> Option<Earlier> {
    if !folder.file_name()?.to_str()?.starts_with(STATE_PREFIX) {
        return None;
    }
    crate::child::end_by_noted_signal(folder);
    let text = std::fs::read(folder.join(STATE_FILE)).ok()?;
    remove_state(folder);
    serde_json::from_slice(&text).ok()
}

pub(crate) fn remove_state(folder: &Path) {
    drop(std::fs::remove_file(folder.join(STATE_FILE)));
    drop(std::fs::remove_dir(folder));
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
    if wants_details() {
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
    let restarts = !again && may_start_again(work.as_ref());
    if restarts && let Some(work) = &work {
        blame(work, &reason);
    }
    if LEADING.swap(true, Ordering::AcqRel) {
        stay_here();
    }
    let place = work.map_or_else(
        || {
            info.location()
                .map_or_else(String::new, |at| format!("rasp crashed at {at}"))
        },
        |work| format!("{} crashed on {}", work.engine, shown(&work.path)),
    );
    leave(
        restarts.then(|| (rasp_crash::suspects().to_vec(), rasp_crash::rounds())),
        &format!("{place}: {reason}"),
    )
}

#[cfg(unix)]
fn end_soon(seconds: u32) {
    if seconds == 0 {
        _ = nix::unistd::alarm::cancel();
    } else {
        LEAVING.store(true, Ordering::Release);
        _ = nix::unistd::alarm::set(seconds);
    }
}

#[cfg(not(unix))]
const fn end_soon(_: u32) {}

#[cfg(unix)]
static LEAVING: LazyLock<Arc<AtomicBool>> = LazyLock::new(Arc::default);

#[cfg(unix)]
fn watch_the_alarm() -> std::io::Result<()> {
    use signal_hook::consts::SIGALRM;
    use signal_hook::flag::{register_conditional_default, register_conditional_shutdown};
    _ = register_conditional_shutdown(SIGALRM, 2, Arc::clone(&LEAVING))?;
    _ = register_conditional_default(SIGALRM, Arc::new(AtomicBool::new(true)))?;
    Ok(())
}

fn wants_details() -> bool {
    std::env::var_os(DETAILS).is_some_and(|value| !value.is_empty())
}

fn may_start_again<'a>(open: impl IntoIterator<Item = &'a Work>) -> bool {
    let mut open = open.into_iter().peekable();
    RESTARTS.load(Ordering::Acquire)
        && !STUCK.load(Ordering::Acquire)
        && open.peek().is_some()
        && open.all(|work| work.optional)
}

fn blame(work: &Work, reason: &str) {
    CRASHED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Crash {
            engine: work.engine.to_owned(),
            path: work.path.to_path_buf(),
            reason: reason.to_owned(),
        });
}

#[cfg(unix)]
fn aborted() {
    end_soon(LONGEST_EXIT);
    HOLDS_A_SIGNAL.store(true, Ordering::Release);
    stopped_from_outside(&rasp_crash::open(), "it ran out of stack or memory", false);
}

fn stopped_from_outside(open: &[Work], reason: &str, all_are_wrong: bool) {
    if LEADING.swap(true, Ordering::AcqRel) {
        return;
    }
    end_soon(LONGEST_EXIT);
    let restarts = may_start_again(open) && (cfg!(unix) || reason != OUT_OF_MEMORY);
    let files = open
        .iter()
        .map(|work| format!("{} on {}", work.engine, shown(&work.path)))
        .collect::<Vec<_>>()
        .join(", ");
    let (wrong, what) = match open {
        [] => (open, format!("rasp crashed: {reason}")),
        [work] => (
            open,
            format!("{} crashed on {}: {reason}", work.engine, shown(&work.path)),
        ),
        _ if all_are_wrong => (open, format!("rasp was stopped, {reason}: {files}")),
        _ => (
            Default::default(),
            format!("rasp crashed, {reason}, during one of these: {files}"),
        ),
    };
    if wants_details() {
        for work in wrong {
            say(&format!(
                "rasp: {} crashed on {}, thread stopped\n{reason}",
                work.engine,
                shown(&work.path)
            ));
        }
    }
    let again = restarts.then(|| {
        if wrong.is_empty() {
            with_suspects(open)
        } else {
            (rasp_crash::suspects().to_vec(), 0)
        }
    });
    leave_blaming(
        wrong,
        reason,
        again.filter(|(_, rounds)| *rounds <= MOST_ROUNDS),
        &what,
    )
}

fn with_suspects(open: &[Work]) -> (Vec<Suspect>, usize) {
    let known = rasp_crash::suspects();
    let suspects = joined(known, open);
    let rounds = rasp_crash::rounds() + usize::from(suspects.len() == known.len());
    (suspects, rounds)
}

fn joined(known: &[Suspect], open: &[Work]) -> Vec<Suspect> {
    let mut suspects = known.to_vec();
    for work in open {
        let suspect = Suspect {
            engine: work.engine.to_owned(),
            path: work.path.to_path_buf(),
        };
        if !suspects.contains(&suspect) {
            suspects.push(suspect);
        }
    }
    suspects
}

fn leave(again: Option<(Vec<Suspect>, usize)>, what: &str) -> ! {
    leave_blaming(&[], "", again, what)
}

fn leave_blaming(
    stopped: &[Work],
    reason: &str,
    mut again: Option<(Vec<Suspect>, usize)>,
    what: &str,
) -> ! {
    end_soon(LONGEST_EXIT);
    if !HOLDS_A_SIGNAL.load(Ordering::Acquire) {
        crate::child::watch_signals();
    }
    let quiet = stop_printing();
    let held = (rasp_write::wait_and_block(), crate::child::end_all());
    let rounds = rasp_crash::rounds() + 1;
    let open = rasp_crash::open();
    let (wrong, finished): (Vec<&Work>, Vec<&Work>) = stopped
        .iter()
        .partition(|work| rounds > MOST_ROUNDS || open.contains(work));
    for work in &wrong {
        blame(work, reason);
    }
    if wrong.is_empty() && !finished.is_empty() {
        again = again.map(|(suspects, _)| (suspects, rounds));
    }
    remove_folders();
    #[cfg(feature = "python")]
    crate::ruff_capture::restore_stdout();
    if std::io::stderr().is_terminal() {
        drop(write!(std::io::stderr().lock(), "\r\x1b[K"));
    }
    let stuck = match again {
        None => String::new(),
        Some(_) if quiet.is_none() => {
            ", and rasp cannot start again without it: something else is still printing".to_owned()
        }
        Some((suspects, rounds)) => restart(suspects, rounds, held).map_or_else(
            |error| format!(", and rasp cannot start again without it: {error}"),
            |()| String::new(),
        ),
    };
    say(&format!(
        "rasp: {what}{stuck}; please report it at {ISSUES}"
    ));
    if let Some(silence) = quiet {
        drop(silence.let_go);
        _ = silence.over.recv();
    }
    end(2)
}

struct Silence {
    let_go: Sender<()>,
    over: Receiver<()>,
}

struct Hush {
    held: Sender<()>,
    until: Receiver<()>,
    over: Sender<()>,
}

fn start_thread(name: &str, run: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    let (ready, is_ready) = channel();
    drop(
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                _ = ready.send(());
                run();
            })?,
    );
    _ = is_ready.recv();
    Ok(())
}

fn watch_printing() {
    let (ask, asked) = channel::<Hush>();
    let watching = start_thread("rasp-stdout", move || {
        for hush in asked {
            let out = std::io::stdout().lock();
            if hush.held.send(()).is_ok() {
                _ = hush.until.recv();
            }
            drop(out);
            _ = hush.over.send(());
        }
    });
    if watching.is_ok() {
        *PRINTING.lock().unwrap_or_else(PoisonError::into_inner) = Some(ask);
    }
}

fn stop_printing() -> Option<Silence> {
    let ask = PRINTING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()?;
    let (held, is_held) = channel();
    let (let_go, until) = channel();
    let (tell, over) = channel();
    ask.send(Hush {
        held,
        until,
        over: tell,
    })
    .ok()?;
    is_held.recv_timeout(LONGEST_PRINT).ok()?;
    Some(Silence { let_go, over })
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

fn restart(suspects: Vec<Suspect>, rounds: usize, held: impl Sized) -> Result<()> {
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
    if let Some(input) = std::env::args_os()
        .skip(1)
        .find(|input| is_read_once(input))
    {
        anyhow::bail!("{} can only be read once", Path::new(&input).display());
    }
    let state = serde_json::to_vec(&Earlier {
        crashes,
        suspects,
        rounds,
        kept: rasp_crash::all_kept(),
    })?;
    let folder = save(&state)?;
    let mut command = Command::new(this_program()?);
    _ = command
        .args(std::env::args_os().skip(1))
        .env(STATE, folder.path())
        .env(RESTARTED, process());
    if crate::child::interrupted() {
        drop(folder);
        drop(held);
        stay_here();
    }
    Err(replace_with(&mut command).into())
}

#[cfg(unix)]
fn is_read_once(argument: &OsStr) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::FileTypeExt as _;
    let bytes = argument.as_bytes();
    let value = bytes
        .iter()
        .position(|byte| *byte == b'=')
        .and_then(|at| bytes.get(at + 1..))
        .unwrap_or_default();
    [argument, OsStr::from_bytes(value)].iter().any(|path| {
        let path = Path::new(path);
        path == Path::new("/dev/stdin")
            || path.starts_with("/dev/fd")
            || std::fs::metadata(path)
                .is_ok_and(|found| found.file_type().is_fifo() || found.file_type().is_socket())
    })
}

#[cfg(not(unix))]
const fn is_read_once(_: &OsStr) -> bool {
    false
}

pub(crate) fn in_a_temporary_place<T>(
    make: impl Fn(&Path) -> std::io::Result<T>,
) -> std::io::Result<T> {
    make(&std::env::temp_dir()).or_else(|error| {
        ["/tmp", "/var/tmp", "/dev/shm"]
            .iter()
            .find_map(|folder| make(Path::new(folder)).ok())
            .ok_or(error)
    })
}

fn save(state: &[u8]) -> std::io::Result<tempfile::TempDir> {
    in_a_temporary_place(|place| {
        let folder = tempfile::Builder::new()
            .prefix(STATE_PREFIX)
            .tempdir_in(place)?;
        if !HOLDS_A_SIGNAL.load(Ordering::Acquire) && !crate::child::note_signals_in(folder.path())
        {
            return Err(std::io::Error::other("rasp cannot watch for signals"));
        }
        std::fs::write(folder.path().join(STATE_FILE), state)?;
        Ok(folder)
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
    format!(
        "{engine} crashed on {} files, so it was stopped and did not finish the others",
        rasp_crash::crashes_of(engine)
    )
}

pub(crate) fn without_crashes(files: &HashSet<PathBuf>) -> usize {
    let resolved = |path: &Path| path.canonicalize().ok();
    let crashed: HashSet<PathBuf> = rasp_crash::crashes()
        .iter()
        .filter_map(|crash| resolved(&crash.path))
        .collect();
    if crashed.is_empty() {
        return files.len();
    }
    files
        .iter()
        .filter(|file| resolved(file).is_none_or(|file| !crashed.contains(&file)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suspect_stays_one_when_another_file_crashes_first() {
        let open = |names: &[&str]| -> Vec<Work> {
            names
                .iter()
                .map(|name| Work {
                    engine: "ruff",
                    path: Path::new(name).into(),
                    optional: true,
                    timed: true,
                    since: std::time::Instant::now(),
                })
                .collect()
        };
        let first = joined(&[], &open(&["a", "b"]));
        let second = joined(&first, &open(&["b", "c"]));
        let names: Vec<_> = second.iter().filter_map(|one| one.path.to_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(joined(&second, &open(&["c", "a"])).len(), 3);
    }
}
