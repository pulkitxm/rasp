use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::findings::{Covered, Engine, Failure};
use super::gate::{Gate, Untouched};
use super::own::{Own, Text, Texts, until_settled};
use super::python_files::PythonFiles;
use super::runs::{Answer, Runner, Target};
use super::tree::{self, Delta, Identity, Tree};
use super::{Message, WatchArgs, depends, is_inside};
use crate::config;
use crate::engine;
use crate::style::plural;

const MOST_RESTARTS: usize = 3;

#[derive(Debug, Clone, Default)]
pub(super) struct Job {
    pub(super) whole: Option<Whole>,
    pub(super) restarts: usize,
    pub(super) is_awaited: bool,
    delta: Delta,
    foreign: BTreeSet<PathBuf>,
    late: BTreeSet<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whole {
    First,
    Again,
}

#[derive(Debug, Default)]
pub(super) struct Known {
    pub(super) units: BTreeSet<String>,
    pub(super) own: Arc<Mutex<Own>>,
    pub(super) gate: Arc<Gate>,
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
            let work = move || {
                let runner = Runner {
                    root: &root,
                    named: &named,
                    python: &python,
                    cancelled: &cancelled,
                    held: None,
                };
                drop(send.send(runner.report(Engine::Lint, Target::Files(&files), false)));
            };
            std::thread::Builder::new().spawn(work).ok()
        });
        Self {
            files,
            cancelled,
            answer,
            thread: thread.flatten(),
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

    pub(super) fn fixed_later(&self) -> BTreeSet<PathBuf> {
        depends::fixed_later(&self.foreign)
    }

    pub(super) fn add_unseen(&mut self, unseen: BTreeSet<PathBuf>) {
        let delta = Delta {
            unseen,
            ..Delta::default()
        };
        self.add(delta, BTreeSet::new(), BTreeSet::new());
    }

    pub(super) fn follow(&mut self, later: Self) {
        self.whole = self.whole.or(later.whole);
        self.is_awaited |= later.is_awaited;
        self.add(later.delta, later.foreign, later.late);
    }
}

#[derive(Debug, Default)]
pub(super) struct Outcome {
    pub(super) answers: Vec<Answer>,
    pub(super) failed: Vec<Failure>,
    pub(super) units: Option<BTreeSet<String>>,
    pub(super) listed: Vec<PathBuf>,
    pub(super) named: BTreeSet<String>,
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
    configs: Arc<config::Tree>,
    engines: Vec<Engine>,
    analyzed: BTreeSet<String>,
    python: Arc<PythonFiles>,
    fmt: bool,
    own: Arc<Mutex<Own>>,
    gate: Arc<Gate>,
    cancelled: Arc<AtomicBool>,
    gives_way: Arc<AtomicBool>,
    fixing: BTreeSet<PathBuf>,
    others: BTreeSet<Identity>,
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
            configs: Arc::clone(&watched.configs),
            engines: [Engine::Check, Engine::Lint, Engine::Deadcode]
                .into_iter()
                .filter(|engine| args.runs(*engine))
                .collect(),
            analyzed: known.units,
            python: Arc::clone(&watched.python),
            fmt: args.fmt,
            own: known.own,
            gate: known.gate,
            cancelled: Arc::clone(&cancelled),
            gives_way: Arc::clone(&gives_way),
            others: if fixing.is_empty() {
                BTreeSet::new()
            } else {
                watched.all_but(&fixing)
            },
            fixing: fixing.clone(),
        };
        let (give, given) = channel::<(Work, Sender<Message>)>();
        let wait = move || {
            if let Ok((work, send)) = given.recv() {
                work.run_and_tell(&send);
            }
        };
        let thread = std::thread::Builder::new().spawn(wait).ok();
        if thread.is_none() {
            work.run_and_tell(&send);
        } else {
            drop(give.send((work, send)));
        }
        Self {
            job,
            cancelled,
            gives_way,
            fixing,
            thread,
            touched: BTreeSet::new(),
        }
    }

    pub(super) fn is_first_look(&self) -> bool {
        self.job.whole == Some(Whole::First)
    }

    pub(super) fn may_write(&self, path: &Path) -> bool {
        self.fixing.contains(path)
    }

    pub(super) fn is_writing(&self) -> bool {
        !self.fixing.is_empty()
    }

    pub(super) fn end_of_fixes(&mut self) -> BTreeSet<PathBuf> {
        let fixed = std::mem::take(&mut self.fixing);
        for path in &fixed {
            _ = self.job.foreign.remove(path);
        }
        fixed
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
    let run = |engine, files| runner.report(engine, Target::Files(files), false);
    Some(match (check.is_empty(), lint.is_empty()) {
        (true, true) => Vec::new(),
        (true, false) => vec![run(Engine::Lint, lint)?],
        (false, true) => vec![run(Engine::Check, check)?],
        (false, false) => {
            let other = || run(Engine::Check, check);
            let (check, lint) = rasp_write::both(other, || run(Engine::Lint, lint));
            vec![lint?, check.flatten()?]
        }
    })
}

pub(super) struct Writer<'a> {
    runner: Runner<'a>,
    gate: &'a Gate,
    others: &'a BTreeSet<Identity>,
    pub(super) failed: Vec<Failure>,
    pub(super) untouched: Untouched,
}

impl<'a> Writer<'a> {
    pub(super) fn new(runner: Runner<'a>, gate: &'a Gate, others: &'a BTreeSet<Identity>) -> Self {
        Self {
            runner,
            gate,
            others,
            failed: Vec::new(),
            untouched: Untouched::default(),
        }
    }

    fn admit(
        &mut self,
        files: &BTreeSet<PathBuf>,
        is_for: impl Fn(&Path) -> bool,
    ) -> Option<BTreeSet<PathBuf>> {
        let files: BTreeSet<PathBuf> = files
            .iter()
            .filter(|file| !self.untouched.holds(file) && is_for(file))
            .cloned()
            .collect();
        let (moved_here, files): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = files
            .into_iter()
            .partition(|file| tree::is_one_of(file, self.others));
        self.untouched.moved_here.extend(moved_here);
        if files.is_empty() {
            return None;
        }
        let (now, untouched) = self.gate.admit(&files);
        self.untouched.later.extend(untouched.later);
        self.untouched.by_git.extend(untouched.by_git);
        (!now.is_empty()).then_some(now)
    }

    fn write(
        &mut self,
        files: &BTreeSet<PathBuf>,
        run: impl FnOnce(Runner<'_>, &BTreeSet<PathBuf>) -> Option<Vec<Failure>>,
    ) -> Option<()> {
        let held = Mutex::default();
        let runner = Runner {
            held: Some(&held),
            ..self.runner
        };
        let mut failed = run(runner, files)?;
        let held = held.into_inner().unwrap_or_else(PoisonError::into_inner);
        if !held.is_empty() {
            failed.retain(|failure| {
                failure.must_be_told() || !failure.message.contains(rasp_write::HELD)
            });
            self.untouched.later.extend(held);
        }
        if failed.iter().any(|failure| failure.certain) {
            self.untouched.failed.extend(files.iter().cloned());
        }
        self.failed.extend(failed);
        Some(())
    }

    pub(super) fn fix(
        &mut self,
        engine: Engine,
        files: &BTreeSet<PathBuf>,
        is_for: impl Fn(&Path) -> bool,
    ) -> Option<()> {
        self.admit(files, is_for).map_or(Some(()), |files| {
            self.write(&files, |runner, files| {
                let answer = runner.report(engine, Target::Files(files), true)?;
                Some(answer.failed)
            })
        })
    }

    pub(super) fn format(&mut self, files: &BTreeSet<PathBuf>) -> Option<()> {
        self.admit(files, crate::cli::is_formattable)
            .map_or(Some(()), |files| {
                self.write(&files, |runner, files| runner.format(files))
            })
    }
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
            held: None,
        }
    }

    fn writer(&self) -> Runner<'_> {
        Runner {
            cancelled: &self.cancelled,
            ..self.runner()
        }
    }

    fn files(&self) -> anyhow::Result<Vec<PathBuf>> {
        let vendored = self.configs.home(&self.root)?.config.files.vendored;
        let entries = engine::walk_with(&self.starts, &[], true, true, vendored);
        Ok(engine::listed(&self.root, entries, &self.configs))
    }

    fn run_and_tell(self, send: &Sender<Message>) {
        let outcome = self.run(send);
        drop(send.send(Message::Done(outcome)));
    }

    fn run(self, send: &Sender<Message>) -> Option<Outcome> {
        let started = Instant::now();
        #[cfg(test)]
        #[cfg(target_os = "linux")]
        super::wake_ups::wait_for_a_turn(&self.root);
        let fixed = self.fix_later()?;
        if !self.fixing.is_empty() {
            drop(send.send(Message::Fixed(fixed)));
            #[cfg(test)]
            #[cfg(target_os = "linux")]
            super::wake_ups::wait_for_a_turn(&self.root);
        }
        let files = match self.files() {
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
        outcome.listed = files;
        outcome.listed.sort_unstable();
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
        let run = |engine| {
            let everything = Target::Everything(&self.named);
            self.runner().report(engine, everything, false)
        };
        let lint = || lints.then(|| run(Engine::Lint));
        let check = || checks.then(|| run(Engine::Check));
        let (check, (lint, unused)) = rasp_write::both(check, || {
            rasp_write::both(lint, || self.deadcode(files, None))
        });
        let mut outcome = unused?;
        if let Some(lint) = lint? {
            let mut lint = lint?;
            lint.found.retain(|found| {
                names.contains(found.path.as_str())
                    || !depends::is_script(Path::new(&found.path))
                    || self.root.join(&found.path).is_symlink()
            });
            outcome.answers.push(lint);
        }
        if let Some(check) = check? {
            outcome.answers.push(check?);
        }
        Some(Outcome {
            what: "checked the whole project".to_owned(),
            ..outcome
        })
    }

    fn deadcode(&self, files: &[PathBuf], only: Option<&Delta>) -> Option<Outcome> {
        if !self.runs(Engine::Deadcode) {
            return Some(Outcome::default());
        }
        let units = crate::deadcode::units(&self.root);
        let names = units.iter().map(|unit| unit.name.clone()).collect();
        let known = self.names(files);
        let mut outcome = Outcome {
            units: Some(names),
            ..Outcome::default()
        };
        for unit in units.iter().filter(|unit| {
            only.is_none_or(|delta| {
                !self.analyzed.contains(&unit.name)
                    || delta
                        .every()
                        .any(|path| tree::shapes_the_walk(path) || unit.reads(path))
            })
        }) {
            let mut answer = self.runner().deadcode(unit)?;
            let found = answer.found.iter().map(|found| &found.path);
            outcome.named.extend(
                found
                    .filter(|name| !known.contains(name.as_str()))
                    .map(ToString::to_string),
            );
            answer.found.retain(|found| {
                is_inside(&self.named, &self.root, &found.path)
                    && (known.contains(found.path.as_str())
                        || !self.root.join(&found.path).is_file()
                        || self.root.join(&found.path).is_symlink())
            });
            outcome.answers.push(answer);
        }
        Some(outcome)
    }

    fn not_own(&self, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let texts = texts(files);
        let own = self.own.lock().unwrap_or_else(PoisonError::into_inner);
        texts
            .into_iter()
            .filter(|(path, text)| !own.holds(path, Some(text.content)))
            .map(|(path, _)| path)
            .collect()
    }

    fn fix_later(&self) -> Option<Vec<Failure>> {
        let mut failed = Vec::new();
        if self.fixing.is_empty() {
            return Some(failed);
        }
        let settled = until_settled(
            &mut (),
            &self.fixing,
            |(), files| texts(files),
            |(), files| {
                let mut writer = Writer::new(self.writer(), &self.gate, &self.others);
                if self.runs(Engine::Check) {
                    writer.fix(Engine::Check, &self.not_own(files), |_| true)?;
                }
                writer.fix(Engine::Lint, files, |_| true)?;
                if self.fmt {
                    writer.format(files)?;
                }
                failed.retain(Failure::must_be_told);
                for failure in writer.failed {
                    if failed.iter().all(|told| told.message != failure.message) {
                        failed.push(failure);
                    }
                }
                Some(writer.untouched)
            },
        )?;
        self.own
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .settle(settled);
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
        let runner = if depends::makes_a_lockfile(&lint) {
            self.writer()
        } else {
            self.runner()
        };
        let unused = || self.deadcode(files, Some(&self.job.delta));
        let found = || side_by_side(&check, &lint, runner);
        let (unused, answers) = rasp_write::both(unused, found);
        let mut answers = answers?;
        let unused = unused.flatten()?;
        answers.extend(unused.answers);
        outcome.units = unused.units;
        outcome.named = unused.named;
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

pub(super) fn texts(files: &BTreeSet<PathBuf>) -> Texts {
    files
        .iter()
        .filter_map(|path| {
            let stamp = tree::stamp(path);
            let content = crate::cache::content(&rasp_write::read_disk(path).ok()?);
            Some((path.clone(), Text { content, stamp }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_came_and_went_during_a_run_is_still_looked_at() {
        let file = BTreeSet::from([PathBuf::from("a")]);
        let created = Delta {
            created: file.clone(),
            ..Delta::default()
        };
        let mut job = Job::default();
        job.add(created, BTreeSet::new(), BTreeSet::new());
        let removed = Delta {
            removed: file.clone(),
            ..Delta::default()
        };
        job.add(removed, BTreeSet::new(), BTreeSet::new());
        assert!(job.delta.is_only_unseen());
        assert_eq!(job.delta.unseen, file);
        let mut job = Job::default();
        job.add_unseen(file.clone());
        assert_eq!(job.delta.unseen, file);
        assert!(job.delta.may_have_come_or_gone(Path::new("a")));
    }
}
