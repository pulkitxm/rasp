use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::Result;

use super::budget::TargetResult;
use super::config::FormFactor;
use super::discover::Folder;
use super::gathered::Gathered;
use super::lighthouse::{self, Options, Refused, Run};
use super::live::Headers;
use super::pages::PathGlobs;
use super::store::{Record, Store, changed_since};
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

#[derive(Debug)]
pub(crate) struct Settings<'a> {
    pub(crate) lighthouse: Options<'a>,
    pub(crate) runs: usize,
    pub(crate) workers: usize,
    pub(crate) quiet_workers: usize,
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

struct Disturbed {
    started: SystemTime,
    retried: Vec<String>,
    first: Option<Run>,
}

impl Default for Disturbed {
    fn default() -> Self {
        Self {
            started: SystemTime::now(),
            retried: Vec::new(),
            first: None,
        }
    }
}

enum Measured {
    Fully(Box<Record>, Vec<String>),
    Disturbed(Box<Disturbed>),
}

fn measure(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    before: Disturbed,
) -> Result<Measured> {
    let Disturbed {
        started,
        mut retried,
        first: loaded,
    } = before;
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
        match lighthouse::run_once(
            worker,
            &options,
            &job.url,
            job.form_factor,
            !runs.is_empty() || loaded.is_some(),
        ) {
            Ok(run)
                if machine == Machine::Busy
                    && !run.is_the_same_on_a_busy_machine(job.form_factor) =>
            {
                return Ok(Measured::Disturbed(Box::new(Disturbed {
                    started,
                    retried,
                    first: Some(runs.into_iter().next().unwrap_or(run)),
                })));
            }
            Ok(run) => runs.push(run),
            Err(error)
                if retried.is_empty()
                    && error.downcast_ref::<Refused>().is_none()
                    && error.downcast_ref::<std::io::Error>().is_none() =>
            {
                retried.push(format!("{error:#}"));
                if machine == Machine::Busy {
                    return Ok(Measured::Disturbed(Box::new(Disturbed {
                        started,
                        retried,
                        first: None,
                    })));
                }
            }
            Err(error) => return Err(error),
        }
    }
    let record = combine(job, settings, started, loaded, runs);
    Ok(Measured::Fully(Box::new(record), retried))
}

fn combine(
    job: &Job,
    settings: &Settings<'_>,
    started: SystemTime,
    mut loaded: Option<Run>,
    mut runs: Vec<Run>,
) -> Record {
    let mut warnings: Vec<String> = Vec::new();
    let mut requested: BTreeSet<String> = BTreeSet::new();
    let mut elsewhere: BTreeSet<String> = BTreeSet::new();
    let moved = loaded.iter().chain(&runs).find_map(|run| run.moved.clone());
    for run in loaded.iter_mut().chain(&mut runs) {
        for warning in run.warnings.drain(..) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        requested.append(&mut run.requested);
        elsewhere.append(&mut run.elsewhere);
    }
    let measurements: Vec<_> = runs.iter().map(|run| run.measurement.clone()).collect();
    let mut median = lighthouse::median(&measurements);
    if let Some(loaded) = &loaded {
        for (category, score) in &loaded.measurement.scores {
            _ = median.scores.entry(category.clone()).or_insert(*score);
        }
    }
    let performance =
        |scores: &BTreeMap<String, f64>| scores.get("performance").copied().unwrap_or(0.0);
    let middle = performance(&median.scores);
    let distance = |run: &Run| (performance(&run.measurement.scores) - middle).abs();
    let nearest = (0..runs.len())
        .min_by(|a, b| {
            let distance = |at: &usize| runs.get(*at).map_or(f64::MAX, distance);
            distance(a).total_cmp(&distance(b))
        })
        .unwrap_or_default();
    let mut runs: Vec<Run> = loaded.into_iter().chain(runs).collect();
    let mut typical = runs.swap_remove(runs.len() - measurements.len() + nearest);
    if let Some(first) = runs.first() {
        typical.with_checks_of(first);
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
    let files = job.folder.as_ref().map(|folder| {
        requested.extend(ALWAYS_READ.map(|path| format!("{}{path}", folder.mount)));
        requested.extend(url::Url::parse(&job.url).map(|url| url.path().to_owned()));
        if prints.is_none()
            || requested
                .iter()
                .any(|address| changed_since(folder, address, started))
        {
            return BTreeMap::new();
        }
        requested
            .iter()
            .map(|address| {
                let print = settings
                    .store
                    .and_then(|store| store.print_of_file(folder, address));
                (address.clone(), print)
            })
            .collect()
    });
    Record {
        saved: 0,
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

enum Step {
    Done(Done),
    Disturbed(Box<Disturbed>),
}

fn store_for<'a>(job: &Job, settings: &Settings<'a>) -> Option<&'a Store> {
    settings
        .store
        .filter(|_| job.folder.is_some() || settings.lighthouse.headers.is_empty())
}

fn saved(job: &Job, settings: &Settings<'_>) -> Option<Done> {
    let store = store_for(job, settings)?;
    let record = store.load(&job.key(store), job.folder.as_ref())?;
    Some(Done::Reused(Box::new(record.without_files())))
}

fn perform(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    before: Disturbed,
) -> Result<Step> {
    match measure(job, settings, worker, machine, before) {
        Ok(Measured::Disturbed(disturbed)) => Ok(Step::Disturbed(disturbed)),
        Ok(Measured::Fully(record, retried)) => {
            if let Some(store) = store_for(job, settings)
                && let Err(error) = store.save(&job.key(store), (*record).clone())
            {
                progress(&format!(
                    "rasp audit: cannot keep the result of {}: {error:#}",
                    job.target
                ));
            }
            let record = Box::new(record.without_files());
            Ok(Step::Done(Done::Measured(record, retried)))
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => Err(error),
        Err(error) => Ok(Step::Done(Done::Failed(format!("{error:#}")))),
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
                lock(&later).push((index, job, Disturbed::default()));
                return Ok(());
            }
            let step = perform(job, settings, worker, machine, Disturbed::default())?;
            match step {
                Step::Done(done) => {
                    lock(&kin).entry(family).or_default().calm += 1;
                    enter(index, done);
                }
                Step::Disturbed(disturbed) => {
                    lock(&kin).entry(family).or_default().disturbed += 1;
                    lock(&later).push((index, job, *disturbed));
                }
            }
            Ok(())
        })?;
        let mut later = later.into_inner().unwrap_or_else(PoisonError::into_inner);
        later.sort_by_key(|(index, ..)| *index);
        let few = workers.get_mut(..quiet).unwrap_or_default();
        spread(few, later, |(index, job, disturbed), worker| {
            if let Step::Done(done) = perform(job, settings, worker, Machine::Quiet, disturbed)? {
                enter(index, done);
            }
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
