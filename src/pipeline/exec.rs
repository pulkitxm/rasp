use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read as _;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer as _};
use serde_json::Value;
use serde_json::value::RawValue;

use super::config::{Shell, Step};
use super::graph::Node;
use super::secrets::Secrets;
use super::serve::Servers;
use crate::canonical::Canonical;
use crate::child::{Leftover, Session};
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{Problem, ToolFailure};
use crate::lsp::details;
use crate::skipped::Skipped;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Background {
    Quiet,
    StillRunning,
}

#[derive(Debug, Clone)]
pub(crate) struct Finished {
    pub(crate) success: bool,
    pub(crate) code: Option<i32>,
    pub(crate) log: String,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) failed: Vec<ToolFailure>,
    pub(crate) waits: bool,
    pub(crate) skipped: bool,
    pub(crate) duration: Duration,
    pub(crate) background: Background,
    pub(super) passing: Vec<PathBuf>,
}

pub(crate) const RUNNING: &str = "RASP_RUNNING";

pub(crate) type Says<'a> = &'a (dyn Fn(&str) + Sync);

pub(crate) struct Context<'a> {
    pub(crate) root: &'a Path,
    pub(crate) config: Option<&'a Path>,
    pub(crate) affected: Option<String>,
    pub(crate) running: String,
    pub(crate) is_strict: bool,
    pub(crate) forget_git: bool,
    pub(crate) secrets: &'a Secrets,
    pub(crate) servers: &'a Servers,
    pub(crate) says: Option<Says<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    Nothing,
    AllItStarted,
    OnlyWhenStopped,
}

struct Teller<'a> {
    says: Option<Says<'a>>,
    told: usize,
}

impl Teller<'_> {
    fn tell(&mut self, bytes: &[u8], is_end: bool) {
        let Some(says) = self.says else {
            return;
        };
        let rest = bytes.get(self.told..).unwrap_or_default();
        let until = if is_end {
            rest.len()
        } else {
            rest.iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |at| at + 1)
        };
        if until > 0 {
            says(&String::from_utf8_lossy(
                rest.get(..until).unwrap_or_default(),
            ));
            self.told += until;
        }
    }
}

#[derive(Debug)]
struct Captured {
    code: Option<i32>,
    output: String,
    is_still_open: bool,
}

fn running_beside(node: &Node, ctx: &Context<'_>) -> String {
    super::turn::name(node).map_or_else(
        || ctx.running.clone(),
        |turn| format!("{}{turn}\n", ctx.running),
    )
}

#[derive(Debug, Clone, Copy)]
struct Notes<'a> {
    waits: &'a Path,
    skipped: &'a Path,
    passing: &'a Path,
    turn: Option<&'a File>,
}

impl Notes<'_> {
    fn tell(self, command: &mut Command) -> &mut Command {
        command
            .env(crate::skipped::WAITS_FILE, self.waits)
            .env(crate::strict::SKIPPED_FILE, self.skipped)
            .env(crate::cache::passing::FILE, self.passing)
    }
}

const LOOK_EVERY: Duration = Duration::from_millis(100);
const LEFT_BEHIND: Duration = Duration::from_secs(2);

const QUIET: Duration = Duration::from_millis(500);

fn drain(receiver: &mpsc::Receiver<Vec<u8>>, bytes: &mut Vec<u8>, quiet: Duration) -> bool {
    let ended = Instant::now();
    loop {
        let left = LEFT_BEHIND.saturating_sub(ended.elapsed()).min(quiet);
        match receiver.recv_timeout(left) {
            Ok(part) if ended.elapsed() < LEFT_BEHIND => bytes.extend(part),
            Ok(_) => return true,
            Err(error) => return error == RecvTimeoutError::Timeout,
        }
    }
}

fn capture(
    command: Command,
    notes: Notes<'_>,
    ends: Ends,
    says: Option<Says<'_>>,
) -> Result<Captured> {
    let program = command.get_program().to_owned();
    let own = (ends != Ends::Nothing)
        .then(|| crate::child::in_own_session(&command))
        .flatten();
    let is_own = own.is_some() || ends != Ends::Nothing && cfg!(windows);
    let mut command = own.unwrap_or(command);
    let (mut reader, writer) = std::io::pipe().context("cannot create a pipe")?;
    _ = notes
        .tell(&mut command)
        .stdin(std::process::Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    let listen = move || {
        let mut buffer = vec![0; 64 * 1024];
        while let Ok(read @ 1..) = reader.read(&mut buffer) {
            let part = buffer.get(..read).unwrap_or_default().to_vec();
            if sender.send(part).is_err() {
                break;
            }
        }
    };
    let started = std::thread::Builder::new().spawn(listen);
    drop(started.context("cannot start a thread that reads what the task prints")?);
    if let Some(turn) = notes.turn {
        crate::orphan::note_start(turn);
    }
    let child = Session::start(&mut command, is_own);
    if let Some(turn) = notes.turn {
        crate::orphan::note(turn, child.as_ref().ok().map(Session::id));
    }
    let mut child =
        child.with_context(|| format!("cannot start the task with {}", program.display()))?;
    drop(command);
    let mut bytes = Vec::new();
    let mut teller = Teller { says, told: 0 };
    let mut looked = Instant::now();
    let status = loop {
        match receiver.recv_timeout(LOOK_EVERY) {
            Ok(part) => {
                bytes.extend(part);
                teller.tell(&bytes, false);
            }
            Err(RecvTimeoutError::Disconnected) => break child.wait()?,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if looked.elapsed() >= LOOK_EVERY {
            looked = Instant::now();
            if let Some(status) = child.try_wait()? {
                break status;
            }
        }
    };
    let was_ended = match ends {
        Ends::OnlyWhenStopped => {
            child.leave();
            false
        }
        Ends::AllItStarted => {
            _ = drain(&receiver, &mut bytes, QUIET);
            child.end()
        }
        Ends::Nothing => child.end(),
    };
    let is_still_open = drain(&receiver, &mut bytes, LEFT_BEHIND);
    teller.tell(&bytes, true);
    let mut output = String::from_utf8_lossy(&bytes).into_owned();
    let said = if is_still_open {
        "rasp: a process this task started in the background is still running\n"
    } else if was_ended {
        "rasp: stopped what this task left running in the background\n"
    } else {
        ""
    };
    if !said.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(said);
    }
    Ok(Captured {
        code: status.code(),
        output,
        is_still_open,
    })
}

#[derive(Debug)]
struct Split {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn split(mut command: Command, notes: Notes<'_>) -> Result<Split> {
    let output = notes
        .tell(&mut command)
        .stdin(std::process::Stdio::null())
        .output()
        .context("cannot start rasp")?;
    Ok(Split {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

const TOKEN: &str = "RASP_GITHUB_TOKEN";

fn sees_token(node: &Node) -> bool {
    let posts = node.spec.run.is_none() && node.spec.step == Some(Step::Audit);
    posts || node.spec.pass_env.iter().any(|name| name == TOKEN)
}

fn base_env(command: &mut Command, node: &Node, ctx: &Context<'_>) {
    crate::child::let_it_reserve_space(command);
    if !sees_token(node) {
        _ = command.env_remove(TOKEN);
    }
    _ = command
        .current_dir(&node.dir)
        .env("RASP_TASK", &node.task)
        .env("RASP_TASK_ID", &node.id)
        .env("RASP_ROOT", ctx.root)
        .env(RUNNING, running_beside(node, ctx));
    if ctx.is_strict {
        _ = command.env(crate::strict::VARIABLE, "1");
    }
    if ctx.forget_git {
        for name in crate::hooks::git::LOCAL_VARIABLES {
            _ = command.env_remove(name);
        }
        if let Some(index) = crate::hooks::git::temporary_index() {
            _ = command.env("GIT_INDEX_FILE", index);
        }
    }
    if let Some(package) = &node.package {
        _ = command
            .env("RASP_PACKAGE", package)
            .env("RASP_PACKAGE_DIR", &node.dir);
    }
    for (key, value) in ctx.secrets.of(node).chain(&node.spec.env) {
        _ = command.env(key, value);
    }
}

fn rasp(node: &Node, ctx: &Context<'_>) -> Result<Command> {
    let mut command = crate::child::rasp().context("cannot locate the rasp binary")?;
    base_env(&mut command, node, ctx);
    _ = command
        .env("NO_COLOR", "1")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY");
    if config_arg(node, ctx).is_some() {
        _ = command.env(crate::config::BESIDE_NAMED, "1");
    }
    Ok(command)
}

fn shell(shell: Shell) -> Result<Command> {
    let sh = crate::hooks::run::shell();
    match shell {
        Shell::Sh => {
            let mut command = Command::new(sh);
            _ = command.arg("-c");
            Ok(command)
        }
        Shell::Bash => {
            let beside = sh.with_file_name(if cfg!(windows) { "bash.exe" } else { "bash" });
            let bash = if cfg!(windows) && beside.is_file() {
                beside
            } else {
                PathBuf::from("bash")
            };
            let mut command = Command::new(bash);
            _ = command.args(["--noprofile", "--norc", "-c"]);
            Ok(command)
        }
        Shell::Pwsh => {
            let program = ["pwsh", "powershell"]
                .into_iter()
                .find_map(crate::child::on_path)
                .context("this task needs PowerShell; install pwsh or remove the task")?;
            let mut command = Command::new(program);
            _ = command.args(["-NoProfile", "-NonInteractive", "-Command"]);
            Ok(command)
        }
    }
}

pub(crate) fn run(node: &Node, ctx: &Context<'_>, turn: Option<&File>) -> Result<Finished> {
    let started = Instant::now();
    let waits_file = tempfile::NamedTempFile::new()?;
    let skipped_file = tempfile::NamedTempFile::new()?;
    let passing_file = tempfile::NamedTempFile::new()?;
    let _leftovers =
        [&waits_file, &skipped_file, &passing_file].map(|file| Leftover::of_a_child(file.path()));
    let notes = Notes {
        waits: waits_file.path(),
        skipped: skipped_file.path(),
        passing: passing_file.path(),
        turn,
    };
    let mut background = Background::Quiet;
    let mut step = match (&node.spec.run, node.spec.step) {
        (Some(script), _) => {
            let kind = node.spec.shell.unwrap_or(Shell::Sh);
            let mut command = shell(kind)?;
            base_env(&mut command, node, ctx);
            if matches!(kind, Shell::Pwsh) {
                _ = command.arg(script);
            } else {
                crate::hooks::run::give_script(&mut command, script);
            }
            if let Some(address) = &node.spec.serves {
                let (code, log) = ctx.servers.start(node, command, address)?;
                StepResult::plain(code, log)
            } else {
                let ends = if ctx.says.is_some() {
                    Ends::OnlyWhenStopped
                } else if node.spec.source.is_some() {
                    Ends::AllItStarted
                } else {
                    Ends::Nothing
                };
                let masked = |text: &str| {
                    if let Some(says) = ctx.says {
                        says(&ctx.secrets.mask(text));
                    }
                };
                let says: Option<Says<'_>> = ctx.says.is_some().then_some(&masked);
                let captured = capture(command, notes, ends, says)?;
                if captured.is_still_open {
                    background = Background::StillRunning;
                }
                StepResult::plain(captured.code, captured.output)
            }
        }
        (None, Some(step)) => builtin(step, node, ctx, notes)?,
        (None, None) => StepResult::plain(Some(0), String::new()),
    };
    if let Some(turn) = turn {
        crate::orphan::note(turn, None);
    }
    ctx.secrets.hide(&mut step.log);
    ctx.secrets.hide_in(&mut step.diagnostics, &mut step.failed);
    let errors = step
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error);
    let waits = waits_file.as_file().metadata()?.len() > 0;
    if waits {
        crate::skipped::tell_that_it_waits();
    }
    let skipped = skipped_file.as_file().metadata()?.len() > 0;
    if skipped {
        crate::strict::tell_the_pipeline(1);
    }
    let failed = &step.failed;
    let is_checked = failed.iter().all(|item| item.problem.is_only_a_warning());
    Ok(Finished {
        success: step.code == Some(0) && !errors && is_checked,
        code: step.code,
        log: step.log,
        diagnostics: step.diagnostics,
        failed: step.failed,
        waits,
        skipped,
        duration: started.elapsed(),
        background,
        passing: crate::cache::passing::told(passing_file.path()),
    })
}

fn affected_arg(node: &Node, ctx: &Context<'_>) -> Option<String> {
    node.follows_affected()
        .then(|| ctx.affected.clone())
        .flatten()
}

struct StepResult {
    code: Option<i32>,
    log: String,
    diagnostics: Vec<Diagnostic>,
    failed: Vec<ToolFailure>,
}

impl StepResult {
    const fn plain(code: Option<i32>, log: String) -> Self {
        Self {
            code,
            log,
            diagnostics: Vec::new(),
            failed: Vec::new(),
        }
    }
}

fn config_arg(node: &Node, ctx: &Context<'_>) -> Option<OsString> {
    let names_one = |arg: &String| arg.starts_with("--config") || arg.starts_with("-c");
    let config = ctx.config?;
    (!node.spec.args.iter().any(names_one)).then(|| {
        let mut arg = OsString::from("--config=");
        arg.push(config);
        arg
    })
}

fn builtin(step: Step, node: &Node, ctx: &Context<'_>, notes: Notes<'_>) -> Result<StepResult> {
    let affected = affected_arg(node, ctx);
    let config = config_arg(node, ctx);
    match step {
        Step::Check | Step::Spell | Step::Env | Step::Schema => {
            let mut command = rasp(node, ctx)?;
            match step {
                Step::Env => _ = command.args(["env", "check"]),
                Step::Schema => _ = command.args(["schema", "validate"]),
                _ => _ = command.arg(step.name()),
            }
            _ = command
                .args(["--format", "json"])
                .args(config.iter())
                .args(affected.iter())
                .args(&node.spec.args);
            let out = split(command, notes)?;
            let value: Option<Value> = serde_json::from_str(out.stdout.trim()).ok();
            let diagnostics = value
                .as_ref()
                .and_then(|value| report(value, &mut Rebase::new(ctx.root), &node.dir));
            let mut log = out.stderr;
            if diagnostics.is_none() {
                log.insert_str(0, &out.stdout);
            }
            log_skipped(&out.stdout, &mut log);
            Ok(StepResult {
                code: out.code,
                log,
                diagnostics: diagnostics.unwrap_or_default(),
                failed: value.as_ref().map_or_else(Vec::new, failures),
            })
        }
        Step::Fmt => {
            let mut command = rasp(node, ctx)?;
            let checks_already = node.spec.args.iter().any(|arg| arg == "--check");
            let shows_its_own = node.spec.args.iter().any(|arg| {
                let name = arg.split('=').next().unwrap_or(arg);
                ["--diff", "--output-format"].contains(&name)
            });
            _ = command
                .arg("fmt")
                .args((!checks_already).then_some("--check"))
                .args(config.iter())
                .args((!shows_its_own).then_some("--output-format=concise"))
                .args(affected.iter())
                .args(&node.spec.args);
            let captured = capture(command, notes, Ends::Nothing, None)?;
            let diagnostics = parse_fmt(&captured.output, ctx.root, &node.dir);
            let failed = unformatted(captured.code, &captured.output);
            let log = captured
                .output
                .split_inclusive('\n')
                .filter(|line| !is_a_finding_too(line))
                .collect();
            Ok(StepResult {
                diagnostics,
                failed,
                ..StepResult::plain(captured.code, log)
            })
        }
        Step::Lint if node.spec.args.is_empty() => {
            let mut command = rasp(node, ctx)?;
            _ = command
                .env(crate::cli::LINT_JSON, "1")
                .arg("lint")
                .args(config.iter())
                .args(crate::cli::ONLY_LOOKS)
                .args(affected.iter());
            let out = split(command, notes)?;
            let mut log = String::new();
            let (diagnostics, failed) = parse_lint(&out.stdout, ctx.root, &node.dir)
                .unwrap_or_else(|| {
                    log.push_str(&out.stdout);
                    (Vec::new(), Vec::new())
                });
            log.push_str(&quiet_stderr(&out.stderr));
            log_skipped(&out.stdout, &mut log);
            Ok(StepResult {
                code: out.code,
                log,
                diagnostics,
                failed,
            })
        }
        Step::Audit => {
            let mut command = rasp(node, ctx)?;
            _ = command
                .args(["audit", "web", "--format", "pretty"])
                .args(config.iter())
                .args(&node.spec.args);
            let captured = capture(command, notes, Ends::Nothing, None)?;
            Ok(StepResult::plain(captured.code, captured.output))
        }
        Step::Lint | Step::Loc => {
            let mut command = rasp(node, ctx)?;
            _ = command.arg(step.name());
            if step == Step::Lint {
                let looks = crate::cli::looks_to_add(&node.spec.args);
                _ = command
                    .args(config.iter())
                    .args(looks)
                    .args(affected.iter());
            }
            _ = command.args(&node.spec.args);
            let captured = capture(command, notes, Ends::Nothing, None)?;
            Ok(StepResult::plain(captured.code, captured.output))
        }
    }
}

#[derive(Deserialize)]
struct SkippedFiles {
    #[serde(default)]
    skipped: Vec<Skipped>,
    #[serde(default, rename = "noFileChecked")]
    nothing: Option<NothingChecked>,
}

#[derive(Deserialize)]
struct NothingChecked {
    message: String,
}

fn log_skipped(stdout: &str, log: &mut String) {
    let documents: Vec<SkippedFiles> = serde_json::Deserializer::from_str(stdout)
        .into_iter::<&RawValue>()
        .map_while(Result::ok)
        .filter(|document| document.get().starts_with('{'))
        .filter_map(|document| serde_json::from_str(document.get()).ok())
        .collect();
    for nothing in documents.iter().filter_map(|told| told.nothing.as_ref()) {
        log.push_str(&nothing.message);
        log.push('\n');
    }
    let skipped: Vec<Skipped> = documents
        .into_iter()
        .flat_map(|told| told.skipped)
        .collect();
    if !skipped.is_empty() {
        log.push_str(&crate::skipped::line(&skipped));
        log.push('\n');
    }
}

fn quiet_stderr(stderr: &str) -> String {
    stderr
        .lines()
        .filter(|line| !line.contains("No Python files found"))
        .fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push('\n');
            text
        })
}

pub(crate) struct Rebase {
    root: PathBuf,
    files: HashMap<OsString, PathBuf>,
    canonical: Canonical,
}

impl Rebase {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
            files: HashMap::new(),
            canonical: Canonical::default(),
        }
    }

    pub(crate) fn path(&mut self, path: &str, child_root: &Path) -> String {
        let candidate = Path::new(path);
        let absolute = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            child_root.join(candidate)
        };
        let Self {
            root,
            files,
            canonical,
        } = self;
        let resolved = files
            .entry(absolute.into_os_string())
            .or_insert_with_key(|absolute| {
                canonical
                    .entry(Path::new(absolute))
                    .unwrap_or_else(|_| PathBuf::from(absolute))
            });
        if let Some(relative) = crate::engine::plain_below(root, resolved) {
            return relative.replace('\\', "/");
        }
        let relative = resolved.strip_prefix(&root).ok().map(Path::to_string_lossy);
        relative
            .or_else(|| crate::engine::below_shown(root, resolved))
            .unwrap_or_else(|| {
                if path.is_empty() || candidate.is_absolute() || child_root.starts_with(&root) {
                    Cow::Borrowed(path)
                } else {
                    dunce::simplified(resolved).to_string_lossy()
                }
            })
            .replace('\\', "/")
    }
}

fn failures(value: &Value) -> Vec<ToolFailure> {
    value
        .get("failed")
        .and_then(|failed| serde_json::from_value(failed.clone()).ok())
        .unwrap_or_default()
}

fn report(value: &Value, rebase: &mut Rebase, dir: &Path) -> Option<Vec<Diagnostic>> {
    let child_root = value
        .get("root")
        .and_then(Value::as_str)
        .map_or_else(|| dir.to_path_buf(), PathBuf::from);
    let diagnostics: Vec<Diagnostic> =
        serde_json::from_value(value.get("diagnostics")?.clone()).ok()?;
    Some(
        diagnostics
            .into_iter()
            .map(|mut d| {
                d.path = rebase.path(&d.path, &child_root).into();
                d
            })
            .collect(),
    )
}

const UNFORMATTED: &str = ": unformatted: ";
const INVALID: &str = ": invalid-syntax: ";

fn of_ruff<'a>(line: &'a str, kind: &str) -> Option<(&'a str, (usize, usize), &'a str)> {
    let (place, message) = line.trim_end().split_once(kind)?;
    let mut parts = place.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let row = parts.next()?.parse().ok()?;
    Some((parts.next()?, (row, column), message))
}

fn is_a_finding_too(line: &str) -> bool {
    let named = line.strip_prefix("would reformat ");
    of_ruff(line, UNFORMATTED).is_some()
        || named.is_some_and(|rest| rest.matches("  ").count() == 1)
}

fn unformatted(code: Option<i32>, output: &str) -> Vec<ToolFailure> {
    let named = |marker: &str| -> Vec<ToolFailure> {
        output
            .lines()
            .filter_map(|line| line.strip_prefix(marker))
            .map(|failure| ToolFailure {
                tool: "rasp fmt".to_owned(),
                problem: Problem::Unformatted,
                message: failure.to_owned(),
            })
            .collect()
    };
    if code != Some(2) {
        return Vec::new();
    }
    let mut failed = named("failed ");
    failed.extend(output.lines().filter_map(|line| {
        let (path, (row, column), message) = of_ruff(line, INVALID)?;
        Some(ToolFailure {
            tool: "rasp fmt".to_owned(),
            problem: Problem::Unformatted,
            message: format!("{path}  {message} at {row}:{column}"),
        })
    }));
    if failed.is_empty() {
        return named("error: ");
    }
    failed
}

fn parse_fmt(output: &str, root: &Path, dir: &Path) -> Vec<Diagnostic> {
    let mut rebase = Rebase::new(root);
    let mut found = Vec::new();
    let mut ruff_pending = false;
    for line in output.lines() {
        let trimmed = line.trim();
        let mut position = (1, 1);
        let path = if trimmed.starts_with("unformatted:") {
            ruff_pending = true;
            continue;
        } else if let Some(rest) = trimmed.strip_prefix("--> ").filter(|_| ruff_pending) {
            ruff_pending = false;
            let mut parts = rest.rsplitn(3, ':');
            let column = parts.next().and_then(|c| c.parse().ok());
            let row = parts.next().and_then(|r| r.parse().ok());
            match (row, column, parts.next()) {
                (Some(row), Some(column), Some(path)) => {
                    position = (row, column);
                    path
                }
                _ => rest,
            }
        } else if let Some((path, place, _)) = of_ruff(trimmed, UNFORMATTED) {
            position = place;
            path
        } else if let Some(rest) = trimmed.strip_prefix("Would reformat: ") {
            rest.trim()
        } else if let Some(rest) = trimmed.strip_prefix("would reformat ") {
            rest.split("  ").next().unwrap_or(rest).trim()
        } else {
            continue;
        };
        let from_dir = dir.join(path);
        let base = if from_dir.exists() { dir } else { root };
        found.push(Diagnostic {
            rule: "fmt".into(),
            severity: Severity::Error,
            path: rebase.path(path, base).into(),
            line: position.0,
            column: position.1,
            end_line: position.0,
            end_column: position.1,
            message: "File is not formatted; run `rasp fmt`".into(),
            source: None,
            fixable: true,
            unsafe_fix: false,
        });
    }
    found
}

#[derive(Deserialize)]
struct Document<'a> {
    #[serde(borrow)]
    version: Option<&'a RawValue>,
    root: Option<String>,
    #[serde(borrow)]
    diagnostics: Option<&'a RawValue>,
    #[serde(borrow)]
    failed: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct RuffItem {
    code: Option<String>,
    filename: Option<String>,
    location: Option<Position>,
    end_location: Option<Position>,
    message: Option<String>,
    fix: Option<RuffFix>,
}

#[derive(Deserialize)]
struct RuffFix {
    applicability: Option<String>,
}

#[derive(Deserialize)]
struct Position {
    row: Option<u64>,
    column: Option<u64>,
}

#[derive(Deserialize)]
struct OxlintItem {
    code: Option<String>,
    filename: Option<String>,
    message: Option<String>,
    help: Option<String>,
    severity: Option<String>,
    labels: Option<Vec<Label>>,
}

#[derive(Deserialize)]
struct Label {
    span: Option<Span>,
}

#[derive(Deserialize)]
struct Span {
    offset: Option<u64>,
    line: Option<u64>,
    column: Option<u64>,
    length: Option<u64>,
}

fn number(value: Option<u64>) -> usize {
    value
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(1)
        .max(1)
}

pub(crate) fn resolve_links(diagnostics: &mut [Diagnostic], root: &Path) {
    let mut rebase = Rebase::new(root);
    for diagnostic in diagnostics {
        diagnostic.path = rebase.path(&diagnostic.path, root).into();
    }
}

struct Each<T, F>(F, PhantomData<T>);

impl<'de, T: Deserialize<'de>, F: FnMut(T)> Visitor<'de> for Each<T, F> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut list: A) -> Result<(), A::Error> {
        while let Some(item) = list.next_element()? {
            (self.0)(item);
        }
        Ok(())
    }
}

fn each<'a, T: Deserialize<'a>>(json: &'a str, take: impl FnMut(T)) -> Option<()> {
    let mut reader = serde_json::Deserializer::from_str(json);
    reader.deserialize_seq(Each(take, PhantomData)).ok()?;
    reader.end().ok()
}

pub(crate) fn parse_lint(
    stdout: &str,
    root: &Path,
    dir: &Path,
) -> Option<(Vec<Diagnostic>, Vec<ToolFailure>)> {
    let documents: Vec<&RawValue> = serde_json::Deserializer::from_str(stdout)
        .into_iter::<&RawValue>()
        .collect::<Result<_, _>>()
        .ok()?;
    if documents.is_empty() {
        return None;
    }
    let mut rebase = Rebase::new(root);
    let mut found = Vec::new();
    let mut failed = Vec::new();
    for document in documents {
        let text = document.get();
        if text.starts_with('[') {
            each(text, |item| found.push(ruff(item, root, &mut rebase)))?;
            continue;
        }
        let object: Document<'_> = serde_json::from_str(text).ok()?;
        let diagnostics = object.diagnostics?.get();
        if object.version.is_some() {
            let child_root = object.root.map_or_else(|| dir.to_path_buf(), PathBuf::from);
            each(diagnostics, |mut d: Diagnostic| {
                d.path = rebase.path(&d.path, &child_root).into();
                found.push(d);
            })?;
            failed.extend(
                object
                    .failed
                    .and_then(|failed| serde_json::from_str::<Vec<ToolFailure>>(failed.get()).ok())
                    .unwrap_or_default(),
            );
        } else {
            each(diagnostics, |item| {
                found.push(oxlint(item, &mut rebase, dir));
            })?;
        }
    }
    Some((found, failed))
}

fn ruff(item: RuffItem, root: &Path, rebase: &mut Rebase) -> Diagnostic {
    let location = item.location.as_ref();
    let end = item.end_location.as_ref();
    let applies = |fix: &RuffFix, name| fix.applicability.as_deref() == Some(name);
    Diagnostic {
        rule: format!("ruff/{}", item.code.as_deref().unwrap_or("syntax")).into(),
        severity: Severity::Error,
        path: rebase
            .path(item.filename.as_deref().unwrap_or_default(), root)
            .into(),
        line: number(location.and_then(|l| l.row)),
        column: number(location.and_then(|l| l.column)),
        end_line: number(end.and_then(|l| l.row)),
        end_column: number(end.and_then(|l| l.column)),
        message: item.message.unwrap_or_default().into(),
        source: None,
        fixable: item
            .fix
            .as_ref()
            .is_some_and(|fix| !applies(fix, "display")),
        unsafe_fix: item.fix.as_ref().is_some_and(|fix| applies(fix, "unsafe")),
    }
}

fn oxlint(item: OxlintItem, rebase: &mut Rebase, dir: &Path) -> Diagnostic {
    let span = item
        .labels
        .as_ref()
        .and_then(|labels| labels.first())
        .and_then(|label| label.span.as_ref());
    let line = number(span.and_then(|s| s.line));
    let column = number(span.and_then(|s| s.column));
    let length = span
        .and_then(|s| s.length)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let offset = span
        .and_then(|s| s.offset)
        .and_then(|n| usize::try_from(n).ok());
    let severity = match item.severity.as_deref() {
        Some("error") => Severity::Error,
        _ => Severity::Warn,
    };
    let mut message = item.message.unwrap_or_default();
    let filename = item
        .filename
        .filter(|name| !name.is_empty())
        .or_else(|| unopened(&message));
    if let Some(help) = &item.help {
        message.push_str(": ");
        message.push_str(help);
    }
    let diagnostic = Diagnostic {
        rule: format!(
            "oxlint/{}",
            oxlint_rule(item.code.as_deref().unwrap_or("oxlint"))
        )
        .into(),
        severity,
        path: rebase
            .path(filename.as_deref().unwrap_or_default(), dir)
            .into(),
        line,
        column,
        end_line: line,
        end_column: column + length,
        message: message.into(),
        source: None,
        fixable: false,
        unsafe_fix: false,
    };
    details::record(&diagnostic, || {
        details::script(offset, length, &diagnostic.message)
    });
    diagnostic
}

fn unopened(message: &str) -> Option<String> {
    let rest = message.strip_prefix("Failed to open file ")?;
    rest.rsplit_once(" with error \"")
        .map(|(path, _)| path.to_owned())
}

fn oxlint_rule(code: &str) -> String {
    match code.split_once('(') {
        Some((plugin, rest)) => format!(
            "{}/{}",
            plugin.trim_start_matches("eslint-plugin-"),
            rest.trim_end_matches(')')
        ),
        None => code.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Rebase, parse_lint, unformatted};

    #[test]
    fn a_file_that_was_not_formatted_is_named_in_every_output_mode() {
        let named = |code, output| -> Vec<String> {
            unformatted(code, output)
                .into_iter()
                .map(|failure| failure.message)
                .collect()
        };
        assert_eq!(named(Some(2), "failed A.kt  crashed\n"), ["A.kt  crashed"]);
        assert_eq!(named(Some(2), "error: A.kt: crashed\n"), ["A.kt: crashed"]);
        assert_eq!(named(Some(1), " failed to load\n"), Vec::<String>::new());
        assert_eq!(named(Some(1), "error: in a diff\n"), Vec::<String>::new());
    }

    #[test]
    fn parse_lint_reads_ruff_oxlint_and_rasp_documents() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let ruff_file = root.join("a.py");
        let stdout = format!(
            concat!(
                "  [{{\"code\":\"F401\",\"filename\":{file},\"location\":{{\"row\":2,\"column\":8}},",
                "\"end_location\":{{\"row\":2,\"column\":10}},\"message\":\"unused\",\"fix\":{{\"edits\":[]}}}},",
                "{{\"code\":null,\"filename\":{file},\"location\":null,\"end_location\":null,\"message\":\"bad\",\"fix\":null}}]\n",
                "{{\"diagnostics\":[{{\"code\":\"eslint(no-debugger)\",\"filename\":\"b.js\",\"message\":\"no debugger\",",
                "\"help\":\"remove it\",\"severity\":\"error\",\"labels\":[{{\"span\":{{\"line\":3,\"column\":5,\"length\":8}}}}]}},",
                "{{\"message\":\"plain\",\"labels\":[]}}],\"number_of_files\":2}}\n",
                "{{\"version\":\"0.0.0\",\"diagnostics\":[{{\"rule\":\"lychee\",\"severity\":\"warn\",\"path\":\"c.md\",",
                "\"line\":1,\"column\":1,\"end_line\":1,\"end_column\":2,\"message\":\"dead link\"}}],",
                "\"failed\":[]}}\n"
            ),
            file = serde_json::to_string(&ruff_file.to_string_lossy()).unwrap()
        );
        let (found, failed) = parse_lint(&stdout, &root, &root).unwrap();
        assert!(failed.is_empty());
        let summary: Vec<String> = found
            .iter()
            .map(|d| {
                format!(
                    "{} {:?} {} {}:{}-{}:{} {} {}",
                    d.rule,
                    d.severity,
                    d.path,
                    d.line,
                    d.column,
                    d.end_line,
                    d.end_column,
                    d.message,
                    d.fixable
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                "ruff/F401 Error a.py 2:8-2:10 unused true",
                "ruff/syntax Error a.py 1:1-1:1 bad false",
                "oxlint/eslint/no-debugger Error b.js 3:5-3:13 no debugger: remove it false",
                "oxlint/oxlint Warn  1:1-1:1 plain false",
                "lychee Warn c.md 1:1-1:2 dead link false",
            ]
        );
        assert!(parse_lint("not json", &root, &root).is_none());
        assert!(parse_lint("{\"version\":\"1\"}", &root, &root).is_none());
    }

    #[test]
    fn rebase_reports_paths_relative_to_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        std::fs::write(root.join("src/deep/a.js"), "").unwrap();
        let mut rebase = Rebase::new(&root);
        assert_eq!(rebase.path("src/deep/a.js", &root), "src/deep/a.js");
        let absolute = root.join("src/deep/a.js");
        assert_eq!(
            rebase.path(&absolute.to_string_lossy(), &root),
            "src/deep/a.js"
        );
        assert_eq!(rebase.path("src/deep/../deep/a.js", &root), "src/deep/a.js");
        assert_eq!(rebase.path("src/missing.js", &root), "src/missing.js");
    }

    #[cfg(unix)]
    #[test]
    fn rebase_follows_symlinked_directories_and_keeps_symlinked_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/a.js"), "").unwrap();
        std::os::unix::fs::symlink(root.join("real/a.js"), root.join("link.js")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("alias")).unwrap();
        let mut rebase = Rebase::new(&root);
        assert_eq!(rebase.path("link.js", &root), "link.js");
        assert_eq!(rebase.path("alias/a.js", &root), "real/a.js");
    }
}
