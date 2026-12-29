use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Output;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use rasp_ci::Severity;
use rasp_ci::shell::{Dialect, Issue, Script};
use serde::Deserialize;

use super::shell::{Flow, LEFT_OUT, SHELLCHECK, is_guessed};
use super::shell_sources::{CONFIGS, sets_shellcheck};
use super::{Crashed, FileFailure, ScriptsUnchecked, cores, run_bounded, tool_command};
use crate::child::{Limits, Stopped, timed_output};

const SCRIPTS_PER_RUN: usize = 64;
const BYTES_PER_RUN: usize = 256 << 10;
const LIMITS_PER_FILE: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Task<'a> {
    settings: Option<&'a Path>,
    dialect: Option<&'static str>,
    excluded: &'a [u32],
    text: &'a str,
}

impl<'a> Task<'a> {
    fn new(script: &'a Script, settings: Option<&'a Path>) -> Self {
        Self {
            settings,
            dialect: script.dialect.map(dialect),
            excluded: script.excluded,
            text: &script.text,
        }
    }
}

struct Job<'a> {
    task: Task<'a>,
    path: PathBuf,
    files: Vec<usize>,
    uses: Vec<usize>,
}

fn batches<'a, 'j>(mut jobs: &'j [Job<'a>], most: usize) -> Vec<&'j [Job<'a>]> {
    let mut found = Vec::new();
    while !jobs.is_empty() {
        let (mut bytes, mut names) = (0, 0);
        let fitting = jobs.iter().take(most).take_while(|job| {
            bytes += job.task.text.len();
            names += job.path.as_os_str().len() + 3;
            bytes <= BYTES_PER_RUN && names <= super::batches::ARGS_BYTES
        });
        let (batch, rest) = jobs.split_at(fitting.count().max(1));
        found.push(batch);
        jobs = rest;
    }
    found
}

#[derive(Clone)]
enum Unread {
    Stopped(String),
    WithoutFlow(String, Vec<Placed>),
    OutOfTime,
    Broken,
}

type Answer = Result<Vec<Placed>, Unread>;

struct Clock {
    limit: Option<Duration>,
    spent: Vec<AtomicU64>,
}

impl Clock {
    fn new(files: usize) -> Self {
        Self {
            limit: Limits::per_file(1).times(LIMITS_PER_FILE),
            spent: std::iter::repeat_with(AtomicU64::default)
                .take(files)
                .collect(),
        }
    }

    fn left(&self, job: &Job<'_>) -> Option<Duration> {
        let limit = self.limit?;
        let spent = job.files.iter().filter_map(|file| self.spent.get(*file));
        spent
            .map(|spent| limit.saturating_sub(Duration::from_nanos(spent.load(Ordering::Relaxed))))
            .max()
    }

    fn is_over(&self, job: &Job<'_>) -> bool {
        self.left(job).is_some_and(|left| left.is_zero())
    }

    fn charge(&self, jobs: &[Job<'_>], time: Duration) {
        let nanos = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        let Some((first, others)) = jobs.split_first() else {
            return;
        };
        for file in &first.files {
            if others.iter().all(|job| job.files.contains(file))
                && let Some(spent) = self.spent.get(*file)
            {
                _ = spent.fetch_add(nanos, Ordering::Relaxed);
            }
        }
    }
}

struct Session<'a> {
    clock: Clock,
    broken: AtomicBool,
    harmless: Job<'a>,
    works: OnceLock<bool>,
}

#[derive(Default)]
struct Answers {
    answers: Vec<Answer>,
    cause: Option<anyhow::Error>,
}

impl Answers {
    fn broken(count: usize, cause: Option<anyhow::Error>) -> Self {
        Self {
            answers: vec![Err(Unread::Broken); count],
            cause,
        }
    }
}

const HARMLESS: &str = "true\n";

pub(super) struct Shellcheck<'a> {
    pub(super) root: &'a Path,
    pub(super) follow_sources: bool,
    pub(super) reads_settings: bool,
}

#[derive(Clone)]
pub(super) struct Placed {
    pub(super) issue: Issue,
    pub(super) end: (usize, usize),
}

impl Placed {
    pub(super) const fn code(&self) -> u32 {
        self.issue.code
    }
}

#[derive(Deserialize)]
struct Report {
    comments: Vec<Comment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    file: PathBuf,
    line: usize,
    column: usize,
    end_line: Option<usize>,
    end_column: Option<usize>,
    level: String,
    code: u32,
    message: String,
}

pub(super) struct Embedded<'a> {
    pub(super) path: &'a str,
    pub(super) scripts: &'a [Script],
    pub(super) lines: Vec<usize>,
    pub(super) settings: Option<&'a Path>,
}

pub(super) struct Checked<T = Issue> {
    pub(super) issues: Vec<Vec<Vec<T>>>,
    pub(super) failed: Vec<FileFailure>,
    pub(super) unchecked: Option<anyhow::Error>,
}

fn stop_of(error: &anyhow::Error) -> Option<String> {
    let stopped = error.downcast_ref::<Stopped>().map(ToString::to_string);
    stopped.or_else(|| error.downcast_ref::<Crashed>().map(ToString::to_string))
}

impl Shellcheck<'_> {
    pub(super) fn check_files(&self, files: &[Embedded<'_>]) -> Checked {
        let Checked {
            issues,
            failed,
            unchecked,
        } = self.check_pieces(files);
        let plain = |script: Vec<Placed>| script.into_iter().map(|placed| placed.issue).collect();
        let issues = issues.into_iter();
        Checked {
            issues: issues
                .map(|file| file.into_iter().map(plain).collect())
                .collect(),
            failed,
            unchecked,
        }
    }

    pub(super) fn check_pieces(&self, files: &[Embedded<'_>]) -> Checked<Placed> {
        let count = files.iter().map(|file| file.scripts.len()).sum();
        let mut answers: Vec<Answer> = vec![Ok(Vec::new()); count];
        let clock = Clock::new(files.len());
        let limit = clock.limit.unwrap_or_default().as_secs();
        let cause = self
            .check(files, clock, &mut answers)
            .unwrap_or_else(|error| {
                answers.fill(Err(Unread::Broken));
                Some(error)
            });
        let mut answers = answers.into_iter();
        let mut issues = Vec::new();
        let mut failed = Vec::new();
        let mut paths = Vec::new();
        for file in files {
            let mut found = Vec::with_capacity(file.scripts.len());
            let mut late = Vec::new();
            let mut broken = false;
            let mut fail = |reason| {
                failed.push(FileFailure {
                    tool: SHELLCHECK.name,
                    path: file.path.to_owned(),
                    reason,
                });
            };
            for (line, answer) in file.lines.iter().zip(answers.by_ref()) {
                match answer {
                    Ok(issues) => {
                        found.push(issues);
                        continue;
                    }
                    Err(Unread::Stopped(reason)) => {
                        fail(format!("{reason} on the script at line {line}"));
                    }
                    Err(Unread::WithoutFlow(reason, issues)) => {
                        fail(format!(
                            "{reason} while it followed the data flow of the script at line {line}, so only the rules that work without it ran on that script; {LEFT_OUT} were left out"
                        ));
                        found.push(issues);
                        continue;
                    }
                    Err(Unread::OutOfTime) => late.push(*line),
                    Err(Unread::Broken) => broken = true,
                }
                found.push(Vec::new());
            }
            if let Some(first) = late.first() {
                fail(format!(
                    "its scripts together take more than {limit}s, so {} of them {} not checked, the first at line {first}",
                    late.len(),
                    if late.len() == 1 { "was" } else { "were" }
                ));
            }
            if broken {
                paths.push(file.path.to_owned());
            }
            issues.push(found);
        }
        let unchecked = (!paths.is_empty()).then(|| {
            let cause =
                cause.unwrap_or_else(|| anyhow::anyhow!("shellcheck gave no answer for them"));
            cause.context(ScriptsUnchecked {
                tool: SHELLCHECK.name,
                paths,
            })
        });
        Checked {
            issues,
            failed,
            unchecked,
        }
    }

    fn check(
        &self,
        files: &[Embedded<'_>],
        clock: Clock,
        checked: &mut [Answer],
    ) -> Result<Option<anyhow::Error>> {
        if checked.is_empty() {
            return Ok(None);
        }
        let mut uses: BTreeMap<Task<'_>, Vec<(usize, usize)>> = BTreeMap::new();
        let scripts = files.iter().enumerate().flat_map(|(file, embedded)| {
            let task = move |script| (file, Task::new(script, embedded.settings));
            embedded.scripts.iter().map(task)
        });
        for (index, (file, task)) in scripts.enumerate() {
            uses.entry(task).or_default().push((index, file));
        }
        let dir = crate::crash::folder().context("cannot create a directory for the scripts")?;
        copy_settings(files, dir.path())?;
        let write = |name: String, task: Task<'_>| {
            let path = dir.path().join(match task.settings {
                Some(file) => named_after(file, &name),
                None => name.into(),
            });
            std::fs::write(&path, task.text)
                .with_context(|| format!("cannot write {}", path.display()))?;
            anyhow::Ok(path)
        };
        let mut jobs = Vec::new();
        for (index, (task, uses)) in uses.into_iter().enumerate() {
            let (uses, mut files): (Vec<usize>, Vec<usize>) = uses.into_iter().unzip();
            files.dedup();
            jobs.push(Job {
                task,
                path: write(index.to_string(), task)?,
                files,
                uses,
            });
        }
        jobs.sort_by(|a, b| {
            let left = (a.task.dialect, a.task.excluded, &a.files);
            left.cmp(&(b.task.dialect, b.task.excluded, &b.files))
        });
        let harmless = Task {
            settings: None,
            dialect: jobs.first().and_then(|job| job.task.dialect),
            excluded: &[],
            text: HARMLESS,
        };
        let session = Session {
            clock,
            broken: AtomicBool::new(false),
            harmless: Job {
                task: harmless,
                path: write("harmless".to_owned(), harmless)?,
                files: Vec::new(),
                uses: Vec::new(),
            },
            works: OnceLock::new(),
        };
        let most = if self.reads_settings {
            SCRIPTS_PER_RUN.max(jobs.len().div_ceil(cores()))
        } else {
            SCRIPTS_PER_RUN
        };
        let runs = jobs
            .chunk_by(|a, b| (a.task.dialect, a.task.excluded) == (b.task.dialect, b.task.excluded))
            .flat_map(|jobs| batches(jobs, most))
            .collect();
        let mut answers = Vec::with_capacity(jobs.len());
        let mut cause = None;
        for ended in run_bounded(runs, cores(), |jobs| self.run_apart(jobs, &session)) {
            let ended = ended.map_err(|_| anyhow::anyhow!("shellcheck panicked"))?;
            answers.extend(ended.answers);
            cause = cause.or(ended.cause);
        }
        for (job, answer) in jobs.iter().zip(answers) {
            for index in &job.uses {
                if let Some(slot) = checked.get_mut(*index) {
                    slot.clone_from(&answer);
                }
            }
        }
        Ok(cause)
    }

    fn works(&self, session: &Session<'_>) -> bool {
        *session.works.get_or_init(|| {
            self.run(
                std::slice::from_ref(&session.harmless),
                None,
                Flow::Followed,
            )
            .0
            .is_ok()
        })
    }

    fn run_apart(&self, jobs: &[Job<'_>], session: &Session<'_>) -> Answers {
        if session.broken.load(Ordering::Relaxed) {
            return Answers::broken(jobs.len(), None);
        }
        let clock = &session.clock;
        let over: Vec<bool> = jobs.iter().map(|job| clock.is_over(job)).collect();
        if over.iter().all(|over| *over) {
            return Answers {
                answers: vec![Err(Unread::OutOfTime); jobs.len()],
                cause: None,
            };
        }
        if over.contains(&true) {
            let mut rest = jobs;
            let parts = over.chunk_by(|a, b| a == b).map(|same| {
                let (part, behind) = rest.split_at(same.len());
                rest = behind;
                part
            });
            return self.run_parts(parts.collect(), session);
        }
        let left = jobs.iter().filter_map(|job| clock.left(job)).max();
        let limits = Limits::per_batch(jobs.len());
        let (result, time) = self.run(jobs, left, Flow::Followed);
        clock.charge(jobs, time);
        let error = match result {
            Ok(issues) => {
                return Answers {
                    answers: issues.into_iter().map(Ok).collect(),
                    cause: None,
                };
            }
            Err(error) => error,
        };
        let Some(reason) = stop_of(&error) else {
            return Answers::broken(jobs.len(), Some(error));
        };
        if !self.works(session) {
            session.broken.store(true, Ordering::Relaxed);
            return Answers::broken(jobs.len(), Some(error));
        }
        if jobs.len() > 1 {
            let mut parts: Vec<_> = jobs.chunk_by(|a, b| a.files == b.files).collect();
            if parts.len() == 1 {
                parts = jobs.iter().map(std::slice::from_ref).collect();
            }
            return self.run_parts(parts, session);
        }
        let ran_out = error
            .downcast_ref::<Stopped>()
            .is_some_and(Stopped::ran_out_of_time);
        let cut_short = limits.within(left) != limits;
        let answer = if ran_out && cut_short {
            Unread::OutOfTime
        } else {
            match self.run_without_flow(jobs, clock) {
                Some(issues) => Unread::WithoutFlow(reason, issues),
                None => Unread::Stopped(reason),
            }
        };
        Answers {
            answers: vec![Err(answer)],
            cause: None,
        }
    }

    fn run_without_flow(&self, jobs: &[Job<'_>], clock: &Clock) -> Option<Vec<Placed>> {
        if jobs.iter().any(|job| clock.is_over(job)) {
            return None;
        }
        let left = jobs.iter().filter_map(|job| clock.left(job)).max();
        let mut issues = self.run(jobs, left, Flow::Ignored).0.ok()?.pop()?;
        issues.retain(|issue| !is_guessed(issue.code()));
        Some(issues)
    }

    fn run_parts(&self, parts: Vec<&[Job<'_>]>, session: &Session<'_>) -> Answers {
        let sizes: Vec<usize> = parts.iter().map(|part| part.len()).collect();
        let mut all = Answers::default();
        let ends = run_bounded(parts, cores().div_ceil(2), |part| {
            self.run_apart(part, session)
        });
        for (ended, size) in ends.into_iter().zip(sizes) {
            let ended = ended.unwrap_or_else(|_| {
                Answers::broken(size, Some(anyhow::anyhow!("shellcheck panicked")))
            });
            all.answers.extend(ended.answers);
            all.cause = all.cause.or(ended.cause);
        }
        all
    }

    fn run(
        &self,
        jobs: &[Job<'_>],
        left: Option<Duration>,
        flow: Flow,
    ) -> (Result<Vec<Vec<Placed>>>, Duration) {
        let Some(first) = jobs.first() else {
            return (Ok(Vec::new()), Duration::ZERO);
        };
        let excluded: Vec<String> = first.task.excluded.iter().map(u32::to_string).collect();
        let mut args = if self.reads_settings {
            vec!["--format=json1".to_owned()]
        } else {
            ["--norc", "-f", "json"].map(str::to_owned).to_vec()
        };
        args.push(format!("--exclude={}", excluded.join(",")));
        args.extend(
            first
                .task
                .dialect
                .map(|dialect| format!("--shell={dialect}")),
        );
        if flow == Flow::Ignored {
            args.push("--extended-analysis=false".to_owned());
        }
        if self.follow_sources {
            args.push("-x".to_owned());
        }
        args.extend(jobs.iter().map(|job| job.path.display().to_string()));
        let binary = match SHELLCHECK.binary() {
            Ok(binary) => binary,
            Err(error) => return (Err(error), Duration::ZERO),
        };
        let mut command = tool_command(&binary, &args, &[], Some(self.root));
        if !self.follow_sources {
            _ = command.env_remove("SHELLCHECK_OPTS");
        }
        let limits = Limits::per_batch(jobs.len()).within(left);
        let (output, time) = timed_output(&mut command, None, limits);
        let output = output
            .map_err(|error| crate::child::blame(error, SHELLCHECK.name, &binary))
            .map_err(|error| SHELLCHECK.without_loader(&binary, error));
        (output.and_then(|output| Self::issues(jobs, &output)), time)
    }

    fn issues(jobs: &[Job<'_>], output: &Output) -> Result<Vec<Vec<Placed>>> {
        if output.status.code().is_none_or(|code| code > 1) {
            bail!(Crashed(format!(
                "shellcheck failed: {}",
                super::reason(output)
            )));
        }
        let comments = serde_json::from_slice(&output.stdout)
            .or_else(|_| {
                let report = serde_json::from_slice(&output.stdout);
                report.map(|report: Report| report.comments)
            })
            .map_err(|_| Crashed("shellcheck printed invalid JSON".to_owned()))?;
        let mut issues = vec![Vec::new(); jobs.len()];
        let own: HashMap<&Path, usize> = jobs
            .iter()
            .enumerate()
            .map(|(index, job)| (&*job.path, index))
            .collect();
        for comment in comments {
            let own = own.get(&*comment.file);
            if let Some(slot) = own.and_then(|index| issues.get_mut(*index)) {
                slot.push(Placed {
                    end: (
                        comment.end_line.unwrap_or(comment.line),
                        comment.end_column.unwrap_or(comment.column),
                    ),
                    issue: Issue {
                        code: comment.code,
                        severity: severity(&comment.level),
                        line: comment.line,
                        column: comment.column,
                        message: comment.message,
                    },
                });
            }
        }
        Ok(issues)
    }
}

pub(super) fn settings_above(known: &mut BTreeMap<PathBuf, bool>, file: &Path) -> bool {
    let mut open = Vec::new();
    let mut found = false;
    for folder in file.ancestors().skip(1) {
        if let Some(known) = known.get(folder) {
            found = *known;
            break;
        }
        open.push(folder);
        if CONFIGS
            .iter()
            .any(|name| sets_shellcheck(&folder.join(name)))
        {
            found = true;
            break;
        }
    }
    known.extend(open.into_iter().map(|folder| (folder.to_path_buf(), found)));
    found
}

fn copied(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .collect()
}

fn named_after(file: &Path, name: &str) -> PathBuf {
    let own = file.file_name().unwrap_or_default().to_string_lossy();
    copied(file).with_file_name(format!("{name}-{own}"))
}

fn copy_settings(files: &[Embedded<'_>], dir: &Path) -> Result<()> {
    let mut folders = BTreeSet::new();
    for file in files.iter().filter_map(|file| file.settings) {
        let above = file.ancestors().skip(1);
        let new = above.take_while(|folder| !folders.contains(folder));
        let new: Vec<&Path> = new.collect();
        folders.extend(new);
    }
    for folder in folders {
        let copy = dir.join(copied(folder));
        std::fs::create_dir_all(&copy)
            .with_context(|| format!("cannot create {}", copy.display()))?;
        for config in CONFIGS.map(|name| folder.join(name)) {
            if let Some(name) = config.file_name().filter(|_| sets_shellcheck(&config)) {
                _ = rasp_write::once_let_go(&config, || std::fs::copy(&config, copy.join(name)))
                    .with_context(|| format!("cannot copy {}", config.display()))?;
            }
        }
    }
    Ok(())
}

const fn dialect(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Sh => "sh",
        Dialect::Bash => "bash",
        Dialect::Dash => "dash",
        Dialect::Ksh => "ksh",
    }
}

fn severity(level: &str) -> Severity {
    match level {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        "info" => Severity::Info,
        _ => Severity::Style,
    }
}
