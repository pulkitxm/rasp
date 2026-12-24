use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::findings::{Engine, Failure};
use super::python_files::PythonFiles;
use super::runs::{Answer, Runner, Target};
use super::tree::{self, Delta, Tree};
use super::{WatchArgs, depends, is_inside};
use crate::config::Config;
use crate::engine;
use crate::style::plural;

const MOST_RESTARTS: usize = 3;

#[derive(Debug, Clone, Default)]
pub(super) struct Job {
    pub(super) everything: bool,
    pub(super) restarts: usize,
    delta: Delta,
    foreign: BTreeSet<PathBuf>,
    late: BTreeSet<PathBuf>,
}

pub(super) type Written = BTreeMap<PathBuf, u128>;

#[derive(Debug, Default)]
pub(super) struct Known {
    pub(super) units: BTreeSet<String>,
    pub(super) written: Arc<Mutex<Written>>,
}

#[derive(Debug)]
pub(super) struct Lint {
    files: BTreeSet<PathBuf>,
    cancelled: Arc<AtomicBool>,
    answer: Receiver<Option<Answer>>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Debug)]
pub(super) enum InTime {
    Answered(Option<Answer>),
    Late(BTreeSet<PathBuf>),
}

impl Lint {
    pub(super) fn start(runner: Runner<'_>, files: BTreeSet<PathBuf>) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (send, answer) = channel();
        let thread = (!files.is_empty()).then(|| {
            let root = runner.root.to_path_buf();
            let named = runner.named.to_vec();
            let python = Arc::clone(runner.python);
            let cancelled = Arc::clone(&cancelled);
            let files = files.clone();
            std::thread::spawn(move || {
                let runner = Runner {
                    root: &root,
                    named: &named,
                    python: &python,
                    cancelled: &cancelled,
                };
                drop(send.send(runner.report(Engine::Lint, Target::Files(&files), false)));
            })
        });
        Self {
            files,
            cancelled,
            answer,
            thread,
        }
    }

    pub(super) fn within(&self, patience: Duration) -> InTime {
        if self.files.is_empty() {
            return InTime::Answered(None);
        }
        if let Ok(Some(answer)) = self.answer.recv_timeout(patience) {
            return InTime::Answered(Some(answer));
        }
        self.cancelled.store(true, Ordering::Release);
        InTime::Late(self.files.clone())
    }

    pub(super) fn finish(mut self) {
        self.end();
    }

    fn end(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

impl Drop for Lint {
    fn drop(&mut self) {
        self.end();
    }
}

impl Job {
    pub(super) fn is_empty(&self) -> bool {
        !self.everything && self.delta.is_empty()
    }

    pub(super) fn add(
        &mut self,
        delta: Delta,
        foreign: BTreeSet<PathBuf>,
        late: BTreeSet<PathBuf>,
    ) {
        self.delta.merge(delta);
        self.foreign.extend(foreign);
        self.late.extend(late);
    }

    pub(super) fn follow(&mut self, later: Self) {
        self.everything |= later.everything;
        self.add(later.delta, later.foreign, later.late);
    }
}

#[derive(Debug, Default)]
pub(super) struct Outcome {
    pub(super) answers: Vec<Answer>,
    pub(super) failed: Vec<Failure>,
    pub(super) units: Option<BTreeSet<String>>,
    pub(super) what: String,
    pub(super) took: Duration,
}

impl Outcome {
    pub(super) const fn is_empty(&self) -> bool {
        self.answers.is_empty() && self.failed.is_empty()
    }
}

#[derive(Debug)]
pub(super) struct Running {
    job: Job,
    cancelled: Arc<AtomicBool>,
    gives_way: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub(super) touched: BTreeSet<String>,
}

struct Work {
    job: Job,
    root: PathBuf,
    starts: Vec<PathBuf>,
    named: Vec<PathBuf>,
    config: Config,
    engines: Vec<Engine>,
    analyzed: BTreeSet<String>,
    python: Arc<PythonFiles>,
    fix: bool,
    fmt: bool,
    written: Arc<Mutex<Written>>,
    cancelled: Arc<AtomicBool>,
    gives_way: Arc<AtomicBool>,
}

impl Running {
    pub(super) fn start(
        job: Job,
        watched: &Tree,
        named: &[PathBuf],
        args: &WatchArgs,
        known: Known,
        done: impl FnOnce(Option<Outcome>) + Send + 'static,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let gives_way = Arc::new(AtomicBool::new(false));
        let work = Work {
            job: job.clone(),
            root: watched.root.clone(),
            starts: watched.starts.clone(),
            named: named.to_vec(),
            config: watched.config.clone(),
            engines: [Engine::Check, Engine::Lint, Engine::Deadcode]
                .into_iter()
                .filter(|engine| args.runs(*engine))
                .collect(),
            analyzed: known.units,
            python: Arc::clone(&watched.python),
            fix: args.fix,
            fmt: args.fmt,
            written: known.written,
            cancelled: Arc::clone(&cancelled),
            gives_way: Arc::clone(&gives_way),
        };
        let thread = std::thread::spawn(move || done(work.run()));
        Self {
            job,
            cancelled,
            gives_way,
            thread: Some(thread),
            touched: BTreeSet::new(),
        }
    }

    pub(super) fn give_way(&self) {
        if !self.job.everything && self.job.restarts < MOST_RESTARTS {
            self.gives_way.store(true, Ordering::Release);
        }
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.gives_way.store(true, Ordering::Release);
    }

    pub(super) fn join(mut self) -> Job {
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
        self.job
    }
}

fn side_by_side(
    check: &BTreeSet<PathBuf>,
    lint: &BTreeSet<PathBuf>,
    runner: Runner<'_>,
) -> Option<Vec<Answer>> {
    std::thread::scope(|scope| {
        let check = (!check.is_empty())
            .then(|| scope.spawn(|| runner.report(Engine::Check, Target::Files(check), false)));
        let mut answers = Vec::new();
        if !lint.is_empty() {
            answers.push(runner.report(Engine::Lint, Target::Files(lint), false)?);
        }
        if let Some(check) = check {
            answers.push(check.join().ok().flatten()?);
        }
        Some(answers)
    })
}

pub(super) fn write(
    runner: Runner<'_>,
    args: &WatchArgs,
    files: &BTreeSet<PathBuf>,
    linted: &BTreeSet<PathBuf>,
) -> Option<Vec<Failure>> {
    let mut failed = Vec::new();
    if args.fix && args.runs(Engine::Check) {
        failed.extend(
            runner
                .report(Engine::Check, Target::Files(files), true)?
                .failed,
        );
    }
    if args.fix && args.runs(Engine::Lint) && !linted.is_empty() {
        failed.extend(
            runner
                .report(Engine::Lint, Target::Files(linted), true)?
                .failed,
        );
    }
    if args.fmt {
        failed.extend(format(runner, files)?);
    }
    Some(failed)
}

fn format(runner: Runner<'_>, files: &BTreeSet<PathBuf>) -> Option<Vec<Failure>> {
    let formatted: BTreeSet<PathBuf> = files
        .iter()
        .filter(|file| crate::cli::is_formattable(file))
        .cloned()
        .collect();
    if formatted.is_empty() {
        return Some(Vec::new());
    }
    runner.format(&formatted)
}

impl Work {
    fn runs(&self, engine: Engine) -> bool {
        self.engines.contains(&engine)
    }

    fn runner(&self) -> Runner<'_> {
        Runner {
            root: &self.root,
            named: &self.named,
            python: &self.python,
            cancelled: &self.gives_way,
        }
    }

    fn writer(&self) -> Runner<'_> {
        Runner {
            cancelled: &self.cancelled,
            ..self.runner()
        }
    }

    fn run(self) -> Option<Outcome> {
        let started = Instant::now();
        let files = engine::collect_files(&self.root, &self.starts, &self.config).ok()?;
        let mut outcome = if self.job.everything {
            self.everything(&files)?
        } else {
            self.dependents(&files)?
        };
        outcome.took = started.elapsed();
        Some(outcome)
    }

    fn names(&self, files: &[PathBuf]) -> BTreeSet<String> {
        files
            .iter()
            .map(|file| engine::relative(&self.root, file))
            .collect()
    }

    fn everything(&self, files: &[PathBuf]) -> Option<Outcome> {
        let lints = self.runs(Engine::Lint) && files.iter().any(|file| depends::is_linted(file));
        std::thread::scope(|scope| {
            let lint = lints.then(|| {
                scope.spawn(|| {
                    self.runner()
                        .report(Engine::Lint, Target::Everything(&self.named), false)
                })
            });
            let (mut answers, units) = self.deadcode(files, None)?;
            if let Some(lint) = lint {
                let mut lint = lint.join().ok().flatten()?;
                let known = self.names(files);
                lint.found.retain(|found| {
                    known.contains(&found.path) || !depends::is_script(Path::new(&found.path))
                });
                answers.push(lint);
            }
            Some(Outcome {
                what: "checked the whole project".to_owned(),
                answers,
                units,
                ..Outcome::default()
            })
        })
    }

    fn deadcode(
        &self,
        files: &[PathBuf],
        only: Option<&Delta>,
    ) -> Option<(Vec<Answer>, Option<BTreeSet<String>>)> {
        if !self.runs(Engine::Deadcode) {
            return Some((Vec::new(), None));
        }
        let units = crate::deadcode::units(&self.root);
        let names = units.iter().map(|unit| unit.name.clone()).collect();
        let known = self.names(files);
        let mut answers = Vec::new();
        for unit in units.iter().filter(|unit| {
            only.is_none_or(|delta| {
                !self.analyzed.contains(&unit.name)
                    || delta
                        .every()
                        .any(|path| tree::shapes_the_walk(path) || unit.reads(path))
            })
        }) {
            let mut answer = self.runner().deadcode(unit)?;
            answer.found.retain(|found| {
                is_inside(&self.named, &self.root, &found.path)
                    && (known.contains(&found.path) || !self.root.join(&found.path).is_file())
            });
            answers.push(answer);
        }
        Some((answers, Some(names)))
    }

    fn fix_later(&self, files: &BTreeSet<PathBuf>, outcome: &mut Outcome) -> Option<()> {
        let foreign: BTreeSet<PathBuf> = files.intersection(&self.job.foreign).cloned().collect();
        if !self.fix || foreign.is_empty() {
            return Some(());
        }
        let before = contents(&foreign);
        let fixed = self
            .runner()
            .report(Engine::Lint, Target::Files(&foreign), true)?;
        outcome.failed.extend(fixed.failed);
        let changed = |before: &BTreeMap<PathBuf, u128>| -> BTreeMap<PathBuf, u128> {
            contents(&foreign)
                .into_iter()
                .filter(|(path, now)| before.get(path) != Some(now))
                .collect()
        };
        let written = changed(&before);
        if self.fmt && !written.is_empty() {
            let files = written.into_keys().collect();
            outcome.failed.extend(format(self.writer(), &files)?);
        }
        self.written
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(changed(&before));
        Some(())
    }

    fn dependents(&self, files: &[PathBuf]) -> Option<Outcome> {
        let mut outcome = Outcome::default();
        let known: BTreeSet<&Path> = files.iter().map(PathBuf::as_path).collect();
        let present: BTreeSet<PathBuf> = self
            .job
            .delta
            .present()
            .into_iter()
            .filter(|path| known.contains(path.as_path()))
            .collect();
        let mut check = BTreeSet::new();
        let mut lint = BTreeSet::new();
        let mut also = BTreeSet::new();
        if self.runs(Engine::Check) || self.runs(Engine::Lint) {
            let found = depends::dependents(&self.root, files, &self.job.delta);
            if self.runs(Engine::Check) {
                check = found.check;
            }
            if self.runs(Engine::Lint) {
                self.fix_later(&depends::fixed_later(&present), &mut outcome)?;
                lint = found.lint;
                lint.extend(depends::linted_later(&present));
                lint.extend(self.job.late.intersection(&present).cloned());
                also = found.also;
            }
        }
        let count = check.union(&lint).count();
        let mut answers = std::thread::scope(|scope| {
            let unused = scope.spawn(|| self.deadcode(files, Some(&self.job.delta)));
            let mut answers = side_by_side(&check, &lint, self.runner())?;
            let (unused, units) = unused.join().ok().flatten()?;
            answers.extend(unused);
            outcome.units = units;
            Some(answers)
        })?;
        for answer in &mut answers {
            if answer.source.engine == Engine::Lint {
                answer
                    .covered
                    .extend(also.iter().map(|path| engine::relative(&self.root, path)));
            }
        }
        let units = answers
            .iter()
            .filter(|answer| answer.source.engine == Engine::Deadcode)
            .count();
        outcome.answers = answers;
        outcome.what = match (count, units) {
            (0, _) => "looked for unused code".to_owned(),
            (count, 0) => format!("checked {} that depend on it", plural(count, "file")),
            (count, _) => format!(
                "checked {} that depend on it, looked for unused code",
                plural(count, "file")
            ),
        };
        Some(outcome)
    }
}

fn contents(files: &BTreeSet<PathBuf>) -> BTreeMap<PathBuf, u128> {
    files
        .iter()
        .filter_map(|path| {
            let bytes = std::fs::read(path).ok()?;
            Some((path.clone(), crate::cache::content(&bytes)))
        })
        .collect()
}
