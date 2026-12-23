use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::ops::ControlFlow;
use std::sync::{Mutex, PoisonError};

use anyhow::Result;

use super::budget::TargetResult;
use super::config::FormFactor;
use super::discover::Folder;
use super::gathered::Gathered;
use super::lighthouse::{self, Options, PERFORMANCE, Refused, Run};
use super::live::Headers;
use super::pages::PathGlobs;
use super::store::{Record, Store};
use super::summary::Failure;
use super::worker::Worker;

const BATCH_PER_WORKER: usize = 32;
const ALWAYS_READ: [&str; 2] = ["/robots.txt", "/favicon.ico"];

#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub(crate) target: String,
    pub(crate) name: Option<String>,
    pub(crate) group: String,
    pub(crate) path: String,
    pub(crate) url: String,
    pub(crate) address: String,
    pub(crate) form_factor: FormFactor,
    pub(crate) folder: Option<Folder>,
}

impl Job {
    fn key(&self, store: &Store) -> String {
        store.key(&self.address, self.form_factor.name())
    }
}

pub(crate) struct Settings<'a> {
    pub(crate) lighthouse: Options<'a>,
    pub(crate) runs: usize,
    pub(crate) workers: usize,
    pub(crate) quiet_workers: usize,
    pub(crate) quiet_only: bool,
    pub(crate) fails: &'a (dyn Fn(&Job, &TargetResult) -> bool + Sync),
    pub(crate) store: Option<&'a Store>,
    pub(crate) allow_redirects: &'a PathGlobs,
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) results: Vec<TargetResult>,
    pub(crate) failed: Vec<Failure>,
    pub(crate) problems: Gathered,
    pub(crate) reused: usize,
    pub(crate) resumed: usize,
}

enum Done {
    Measured(Box<Record>, Vec<String>),
    Reused(Box<Record>),
    Failed(String),
}

pub(crate) fn progress(text: &str) {
    let mut err = std::io::stderr().lock();
    drop(writeln!(err, "{}", super::report::inert(text)));
}

#[derive(Clone, Copy, PartialEq)]
enum Machine {
    Busy,
    Quiet,
}

#[derive(Default)]
struct Attempt {
    retried: Vec<String>,
    runs: Vec<Run>,
}

fn measure(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    before: Attempt,
) -> Result<ControlFlow<Attempt, (Record, Vec<String>)>> {
    let Attempt {
        mut retried,
        runs: loaded,
    } = before;
    let mut tries_left = 1;
    let mut runs: Vec<Run> = Vec::new();
    let none = Headers::default();
    let options = Options {
        headers: if job.folder.is_some() {
            &none
        } else {
            settings.lighthouse.headers
        },
        ..settings.lighthouse
    };
    while runs.len() < settings.runs {
        let checked = loaded.iter().chain(&runs).any(has_all_checks);
        match lighthouse::run_once(worker, &options, &job.url, job.form_factor, checked) {
            Ok(run) => {
                let calm = machine == Machine::Quiet || run.is_calm(job.form_factor);
                runs.push(run);
                if !calm {
                    return Ok(ControlFlow::Break(Attempt { retried, runs }));
                }
            }
            Err(error) if error.downcast_ref::<std::io::Error>().is_some() => return Err(error),
            Err(error) if machine == Machine::Busy => {
                retried.push(format!("{error:#}"));
                return Ok(ControlFlow::Break(Attempt { retried, runs }));
            }
            Err(error) if tries_left > 0 && error.downcast_ref::<Refused>().is_none() => {
                retried.push(format!("{error:#}"));
                tries_left -= 1;
            }
            Err(error) => return Err(error),
        }
    }
    let mut record = combine(job, settings, loaded, runs);
    record.busy = machine == Machine::Busy;
    if record.busy && record.result.moved.is_none() && (settings.fails)(job, &record.result) {
        let runs = Vec::new();
        return Ok(ControlFlow::Break(Attempt { retried, runs }));
    }
    Ok(ControlFlow::Continue((record, retried)))
}

fn has_all_checks(run: &Run) -> bool {
    run.has_checks() && run.warnings.is_empty()
}

fn combine(job: &Job, settings: &Settings<'_>, loaded: Vec<Run>, runs: Vec<Run>) -> Record {
    let measurements: Vec<_> = runs.iter().map(|run| run.measurement.clone()).collect();
    let mut median = lighthouse::median(&measurements);
    let performance = |scores: &BTreeMap<String, f64>| scores.get(PERFORMANCE).copied();
    let middle = performance(&median.scores).unwrap_or_default();
    let distance = |run: &Run| {
        performance(&run.measurement.scores).map_or(f64::MAX, |score| (score - middle).abs())
    };
    let nearest = runs
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .map_or(0, |(at, _)| at);
    let nearest = loaded.len() + nearest;
    let was_loaded = loaded.len();
    let mut all: Vec<Run> = loaded.into_iter().chain(runs).collect();
    let moved = all.iter().find_map(|run| run.moved.clone());
    let checked = all
        .iter()
        .position(has_all_checks)
        .or_else(|| all.iter().position(Run::has_checks))
        .unwrap_or_default();
    let mut warnings: Vec<String> = Vec::new();
    let mut requested: BTreeSet<String> = BTreeSet::new();
    let mut elsewhere: BTreeSet<String> = BTreeSet::new();
    for (at, run) in all.iter_mut().enumerate() {
        let counts = at >= was_loaded || at == checked;
        for warning in run.warnings.drain(..).filter(|_| counts) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        requested.append(&mut run.requested);
        elsewhere.append(&mut run.elsewhere);
    }
    let mut typical = all.get(nearest).cloned().unwrap_or_default();
    if !typical.has_checks()
        && let Some(run) = all.get(checked)
    {
        typical.with_checks_of(run);
        for (category, score) in &run.measurement.scores {
            if category != PERFORMANCE {
                _ = median.scores.entry(category.clone()).or_insert(*score);
            }
        }
    }
    let prints: Option<BTreeMap<String, String>> =
        settings.store.filter(|_| job.folder.is_some()).map_or_else(
            || Some(BTreeMap::new()),
            |store| {
                elsewhere
                    .into_iter()
                    .map(|url| store.print_of(&url).map(|print| (url, print)))
                    .collect()
            },
        );
    let files = job
        .folder
        .as_ref()
        .zip(settings.store)
        .map(|(folder, store)| {
            requested.extend(ALWAYS_READ.map(|path| format!("{}{path}", folder.mount)));
            requested.extend(url::Url::parse(&job.url).map(|url| url.path().to_owned()));
            if prints.is_none()
                || requested
                    .iter()
                    .any(|address| store.changed_meanwhile(folder, address))
            {
                return BTreeMap::new();
            }
            requested
                .iter()
                .map(|address| (address.clone(), store.print_of_file(folder, address)))
                .collect()
        });
    Record {
        saved: 0,
        busy: false,
        files,
        elsewhere: prints.unwrap_or_default(),
        audits: typical.audits,
        result: TargetResult {
            form_factor: job.form_factor,
            runs: settings.runs,
            median,
            moved,
            warnings,
            problems: typical.problems,
            ..TargetResult::default()
        },
    }
}

fn store_for<'a>(job: &Job, settings: &Settings<'a>) -> Option<&'a Store> {
    settings
        .store
        .filter(|_| job.folder.is_some() || settings.lighthouse.headers.is_empty())
}

fn saved(job: &Job, settings: &Settings<'_>) -> Option<Done> {
    let store = store_for(job, settings)?;
    let record = store
        .load(&job.key(store), job.folder.as_ref())
        .filter(|record| {
            let quiet_only = settings.quiet_only || (settings.fails)(job, &record.result);
            !(record.busy && quiet_only)
        })?;
    Some(Done::Reused(Box::new(record.without_files())))
}

fn perform(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    before: Attempt,
) -> Result<ControlFlow<Attempt, Done>> {
    match measure(job, settings, worker, machine, before) {
        Ok(ControlFlow::Break(attempt)) => Ok(ControlFlow::Break(attempt)),
        Ok(ControlFlow::Continue((record, retried))) => {
            if let Some(store) = store_for(job, settings)
                && let Err(error) = store.save(&job.key(store), record.clone())
            {
                progress(&format!(
                    "rasp audit: cannot keep the result of {}: {error:#}",
                    job.target
                ));
            }
            let record = Box::new(record.without_files());
            Ok(ControlFlow::Continue(Done::Measured(record, retried)))
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => Err(error),
        Err(error) => Ok(ControlFlow::Continue(Done::Failed(format!("{error:#}")))),
    }
}

fn scores(result: &TargetResult) -> String {
    super::config::CATEGORIES
        .iter()
        .filter_map(|category| {
            let score = super::budget::format_score(result.score(category)?);
            Some(format!("{} {score}", super::budget::metric_label(category)))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn in_short(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or(text);
    lines
        .next()
        .filter(|_| first.ends_with(':'))
        .map_or_else(|| first.to_owned(), |reason| format!("{first} {reason}"))
}

fn tell(job: &Job, done: &Done, finished: usize, total: usize, headers: &Headers) {
    let progress = |line: &str| progress(&headers.redact(line));
    let page = format!("{} [{}]", job.target, job.form_factor.name());
    let head = format!("rasp audit: {finished}/{total} {page}");
    match done {
        Done::Measured(record, retried) => {
            for reason in retried {
                progress(&format!(
                    "rasp audit: {page} needed a second try: {}",
                    in_short(reason)
                ));
            }
            progress(&format!("{head} {}", scores(&record.result)));
        }
        Done::Reused(record) => {
            progress(&format!("{head} {} (unchanged)", scores(&record.result)));
        }
        Done::Failed(reason) => progress(&format!("{head} failed: {}", in_short(reason))),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failure(job: &Job, message: String) -> Failure {
    Failure {
        target: job.target.clone(),
        url: job.url.clone(),
        form_factor: Some(job.form_factor),
        message,
    }
}

pub(crate) fn scored_another_page(
    path: &str,
    url: &str,
    to: &str,
    allowed: &PathGlobs,
) -> Option<String> {
    if allowed.matches(path) {
        return None;
    }
    if to.starts_with("chrome-error:") {
        return Some("it leaves for an address that Chrome could not open".to_owned());
    }
    let to = url::Url::parse(url)
        .ok()
        .map(|url| super::live::origin(&url))
        .and_then(|origin| to.strip_prefix(&origin))
        .filter(|path| path.starts_with('/'))
        .unwrap_or(to);
    Some(format!(
        "it ends on {to}, so the result would be that of another page; audit that one, exclude this one, or list it in allow-redirects under [audit.web]"
    ))
}

#[derive(Default)]
struct Ledger {
    early: BTreeMap<usize, Done>,
    settled: usize,
    finished: usize,
    outcome: Outcome,
}

impl Ledger {
    fn enter(&mut self, jobs: &[Job], index: usize, done: Done, settings: &Settings<'_>) {
        self.finished += 1;
        if let Some(job) = jobs.get(index) {
            tell(
                job,
                &done,
                self.finished,
                jobs.len(),
                settings.lighthouse.headers,
            );
        }
        drop(self.early.insert(index, done));
        while let Some(done) = self.early.remove(&self.settled) {
            if let Some(job) = jobs.get(self.settled) {
                self.outcome.settle(job, done, settings.allow_redirects);
            }
            self.settled += 1;
        }
    }
}

impl Outcome {
    fn settle(&mut self, job: &Job, done: Done, allowed: &PathGlobs) {
        let record = match done {
            Done::Measured(record, _) => record,
            Done::Reused(record) => {
                if job.folder.is_some() {
                    self.reused += 1;
                } else {
                    self.resumed += 1;
                }
                record
            }
            Done::Failed(message) => {
                self.failed.push(failure(job, message));
                return;
            }
        };
        let Record {
            mut result, audits, ..
        } = *record;
        if let Some(message) = result
            .moved
            .as_deref()
            .and_then(|to| scored_another_page(&job.path, &job.url, to, allowed))
        {
            self.failed.push(failure(job, message));
            return;
        }
        self.problems.about(audits);
        self.problems.add(&job.target, &mut result.problems);
        self.results.push(TargetResult {
            target: job.target.clone(),
            name: job.name.clone(),
            path: job.path.clone(),
            group: job.group.clone(),
            url: job.url.clone(),
            ..result
        });
    }
}

fn spread<T: Send>(
    workers: &mut [Option<Worker>],
    work: Vec<T>,
    each: impl Fn(T, &mut Option<Worker>) -> Result<()> + Sync,
) -> Result<()> {
    let work = Mutex::new(work.into_iter());
    let broken = Mutex::new(None);
    std::thread::scope(|scope| {
        for worker in workers {
            drop(scope.spawn(|| {
                while lock(&broken).is_none() {
                    let Some(item) = lock(&work).next() else {
                        break;
                    };
                    if let Err(error) = each(item, worker) {
                        _ = lock(&broken).get_or_insert(error);
                    }
                }
            }));
        }
    });
    broken
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .map_or(Ok(()), Err)
}

#[derive(Default)]
struct Kin {
    calm: usize,
    disturbed: usize,
}

pub(crate) fn run(jobs: &[Job], settings: &Settings<'_>) -> Result<Outcome> {
    let ledger = Mutex::new(Ledger::default());
    let enter = |index, done| lock(&ledger).enter(jobs, index, done, settings);
    let kin: Mutex<BTreeMap<(&str, FormFactor), Kin>> = Mutex::default();
    let most = settings.workers.clamp(1, jobs.len().max(1));
    let quiet = settings.quiet_workers.clamp(1, most);
    let most = if settings.quiet_only { quiet } else { most };
    let machine = if most > quiet {
        Machine::Busy
    } else {
        Machine::Quiet
    };
    let mut workers: Vec<Option<Worker>> = std::iter::repeat_with(|| None).take(most).collect();
    let numbered: Vec<(usize, &Job)> = jobs.iter().enumerate().collect();
    for batch in numbered.chunks(most * BATCH_PER_WORKER) {
        let later = Mutex::new(Vec::new());
        spread(&mut workers, batch.to_vec(), |(index, job), worker| {
            if let Some(done) = saved(job, settings) {
                enter(index, done);
                return Ok(());
            }
            let family = (job.group.as_str(), job.form_factor);
            let known = lock(&kin)
                .get(&family)
                .is_some_and(|kin| kin.disturbed > kin.calm + 1);
            if known {
                lock(&later).push((index, job, Attempt::default()));
                return Ok(());
            }
            let step = perform(job, settings, worker, machine, Attempt::default())?;
            match step {
                ControlFlow::Continue(done) => {
                    lock(&kin).entry(family).or_default().calm += 1;
                    enter(index, done);
                }
                ControlFlow::Break(attempt) => {
                    lock(&kin).entry(family).or_default().disturbed += 1;
                    lock(&later).push((index, job, attempt));
                }
            }
            Ok(())
        })?;
        let mut later = later.into_inner().unwrap_or_else(PoisonError::into_inner);
        later.sort_by_key(|(index, ..)| *index);
        if later
            .iter()
            .any(|(_, _, attempt)| !attempt.retried.is_empty())
        {
            workers
                .iter_mut()
                .skip(quiet)
                .for_each(|worker| *worker = None);
        }
        let few = workers.get_mut(..quiet).unwrap_or_default();
        spread(few, later, |(index, job, attempt), worker| {
            let done = match perform(job, settings, worker, Machine::Quiet, attempt)? {
                ControlFlow::Continue(done) => done,
                ControlFlow::Break(_) => Done::Failed("it was never measured in quiet".to_owned()),
            };
            enter(index, done);
            Ok(())
        })?;
    }
    if let Some(store) = settings.store {
        jobs.iter()
            .filter(|job| job.folder.is_none())
            .for_each(|job| store.forget(&job.key(store)));
        store.tidy();
    }
    Ok(ledger
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .outcome)
}
