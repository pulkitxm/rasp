use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::findings::{Covered, Engine, Failure};
use super::python_files::PythonFiles;
use super::runs::{Answer, Runner, Target};
use super::tree::{self, Delta, Tree};
use super::{MOST_FIX_ROUNDS, Message, WatchArgs, depends, is_inside};
use crate::config::Config;
use crate::engine;
use crate::style::plural;

const MOST_RESTARTS: usize = 3;

#[derive(Debug, Clone, Default)]
pub(super) struct Job {
    pub(super) whole: Option<Whole>,
    pub(super) restarts: usize,
    delta: Delta,
    foreign: BTreeSet<PathBuf>,
    late: BTreeSet<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whole {
    First,
    Again,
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
        self.whole.is_none() && self.delta.is_empty()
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
        self.whole = self.whole.or(later.whole);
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

#[derive(Debug)]
pub(super) struct Running {
    job: Job,
    cancelled: Arc<AtomicBool>,
    gives_way: Arc<AtomicBool>,
    fixing: BTreeSet<PathBuf>,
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
    fmt: bool,
    written: Arc<Mutex<Written>>,
    cancelled: Arc<AtomicBool>,
    gives_way: Arc<AtomicBool>,
    fixing: BTreeSet<PathBuf>,
}

impl Running {
    pub(super) fn start(
        job: Job,
        watched: &Tree,
        named: &[PathBuf],
        args: &WatchArgs,
        known: Known,
        send: Sender<Message>,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let gives_way = Arc::new(AtomicBool::new(false));
        let fixing: BTreeSet<PathBuf> = if args.fix && args.runs(Engine::Lint) {
            depends::fixed_later(&job.delta.present())
                .intersection(&job.foreign)
                .filter(|path| watched.is_watched(path))
                .cloned()
                .collect()
        } else {
            BTreeSet::new()
        };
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
            fmt: args.fmt,
            written: known.written,
            cancelled: Arc::clone(&cancelled),
            gives_way: Arc::clone(&gives_way),
            fixing: fixing.clone(),
        };
        let thread = std::thread::spawn(move || {
            let outcome = work.run(&send);
            drop(send.send(Message::Done(outcome)));
        });
        Self {
            job,
            cancelled,
            gives_way,
            fixing,
            thread: Some(thread),
            touched: BTreeSet::new(),
        }
    }

    pub(super) fn may_write(&self, path: &Path) -> bool {
        self.fixing.contains(path)
    }

    pub(super) fn is_writing(&self) -> bool {
        !self.fixing.is_empty()
    }

    pub(super) fn end_of_fixes(&mut self) {
        for path in std::mem::take(&mut self.fixing) {
            _ = self.job.foreign.remove(&path);
        }
    }

    pub(super) fn give_way(&self) {
        if self.job.whole.is_none() && self.job.restarts < MOST_RESTARTS {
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

pub(super) fn until_settled<State>(
    state: &mut State,
    files: &BTreeSet<PathBuf>,
    mut read: impl FnMut(&mut State, &BTreeSet<PathBuf>) -> Written,
    mut write: impl FnMut(&mut State, &BTreeSet<PathBuf>) -> Option<()>,
) -> Option<Written> {
    let mut left = files.clone();
    let mut last = read(state, &left);
    for _ in 0..MOST_FIX_ROUNDS {
        write(state, &left)?;
        let now = read(state, &left);
        left = now
            .iter()
            .filter(|(path, content)| last.get(*path) != Some(*content))
            .map(|(path, _)| path.clone())
            .collect();
        last.extend(now);
        if left.is_empty() {
            break;
        }
    }
    Some(last)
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

    fn run(self, send: &Sender<Message>) -> Option<Outcome> {
        let started = Instant::now();
        let fixed = self.fix_later()?;
        if !self.fixing.is_empty() {
            drop(send.send(Message::Fixed));
        }
        let files = match engine::collect_files(&self.root, &self.starts, &self.config) {
            Ok(files) => files,
            Err(error) => {
                return Some(Outcome {
                    failed: vec![Failure {
                        message: format!("{error:#}"),
                        certain: true,
                        files: Covered::Everything,
                    }],
                    ..Outcome::default()
                });
            }
        };
        let mut outcome = if self.job.whole.is_some() {
            self.everything(&files)?
        } else {
            self.dependents(&files)?
        };
        outcome.failed.extend(fixed);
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
        let checks = self.job.whole == Some(Whole::Again) && self.runs(Engine::Check);
        let names = self.names(files);
        std::thread::scope(|scope| {
            let check = checks.then(|| {
                scope.spawn(|| {
                    self.runner()
                        .report(Engine::Check, Target::Everything(&self.named), false)
                })
            });
            let lint = lints.then(|| {
                scope.spawn(|| {
                    self.runner()
                        .report(Engine::Lint, Target::Everything(&self.named), false)
                })
            });
            let (mut answers, units) = self.deadcode(files, None)?;
            if let Some(lint) = lint {
                let mut lint = lint.join().ok().flatten()?;
                lint.found.retain(|found| {
                    names.contains(&found.path)
                        || !depends::is_script(Path::new(&found.path))
                        || self.root.join(&found.path).is_symlink()
                });
                answers.push(lint);
            }
            if let Some(check) = check {
                answers.push(check.join().ok().flatten()?);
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
                    && (known.contains(&found.path)
                        || !self.root.join(&found.path).is_file()
                        || self.root.join(&found.path).is_symlink())
            });
            answers.push(answer);
        }
        Some((answers, Some(names)))
    }

    fn fix_later(&self) -> Option<Vec<Failure>> {
        let mut failed = Vec::new();
        if self.fixing.is_empty() {
            return Some(failed);
        }
        let settled = until_settled(
            &mut (),
            &self.fixing,
            |(), files| contents(files),
            |(), files| {
                let runner = self.writer();
                failed = runner
                    .report(Engine::Lint, Target::Files(files), true)?
                    .failed;
                if self.fmt {
                    failed.extend(format(runner, files)?);
                }
                Some(())
            },
        )?;
        self.written
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(settled);
        Some(failed)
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
                lint = found.lint;
                lint.extend(depends::linted_later(&present));
                lint.extend(self.job.late.intersection(&present).cloned());
                lint = depends::with_sourced(lint, files.iter());
                also = found.also;
            }
        }
        let count = check.union(&lint).count();
        let mut answers = std::thread::scope(|scope| {
            let unused = scope.spawn(|| self.deadcode(files, Some(&self.job.delta)));
            let runner = if depends::makes_a_lockfile(&lint) {
                self.writer()
            } else {
                self.runner()
            };
            let mut answers = side_by_side(&check, &lint, runner)?;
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

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    fn settle(texts: &[u128], next: impl Fn(u128) -> u128) -> (u128, usize) {
        let file = PathBuf::from("a");
        let mut saves = VecDeque::from(texts.to_vec());
        let first = saves.pop_front().unwrap();
        let mut state = (saves, first, 0);
        let settled = until_settled(
            &mut state,
            &BTreeSet::from([file.clone()]),
            |state, _| BTreeMap::from([(PathBuf::from("a"), state.1)]),
            |state, _| {
                state.1 = state.0.pop_front().unwrap_or_else(|| next(state.1));
                state.2 += 1;
                Some(())
            },
        );
        (settled.unwrap()[&file], state.2)
    }

    #[test]
    fn a_file_is_written_until_a_round_leaves_it_alone() {
        let even = |text: u128| text / 2 * 2;
        assert_eq!(settle(&[2], even), (2, 1));
        assert_eq!(settle(&[3], even), (2, 2));
        assert_eq!(settle(&[3, 5, 3], even), (2, 4));
        assert_eq!(settle(&[3], |text| text + 1).1, MOST_FIX_ROUNDS);
    }
}
