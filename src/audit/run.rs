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
use crate::style::plural;

const BATCH_PER_WORKER: usize = 32;
const SAMPLES_PER_WORKER: usize = 2;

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
    pub(crate) keep_quiet: bool,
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
    pub(crate) kept: BTreeMap<usize, Kept>,
    pub(crate) resumed: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum Done {
    Measured {
        record: Box<Record>,
        retried: Vec<String>,
        is_calm: bool,
        is_saved: bool,
    },
    Reused(Box<Record>),
    Failed(String),
}

#[derive(Debug)]
pub(crate) enum Kept {
    Here(Done),
    OnDisk { was_reused: bool },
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

type Measured = (Record, Vec<String>, bool);

fn measure(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    mut retried: Vec<String>,
) -> Result<ControlFlow<Vec<String>, Measured>> {
    let is_busy = machine == Machine::Busy;
    let mut tries_left = 1;
    let mut is_calm = true;
    let mut runs: Vec<Run> = Vec::new();
    while runs.len() < settings.runs {
        let checked = runs.iter().any(has_all_checks);
        match lighthouse::run_once(
            worker,
            &settings.lighthouse,
            &job.url,
            job.form_factor,
            checked,
        ) {
            Ok(run) => {
                is_calm &= run.is_calm(job.form_factor);
                let leaves = another_page_of(job, run.moved.as_deref(), settings.allow_redirects);
                if is_busy && (!is_calm || leaves.is_some()) {
                    return Ok(ControlFlow::Break(retried));
                }
                runs.push(run);
            }
            Err(error) if is_busy => {
                retried.push(format!("{error:#}"));
                return Ok(ControlFlow::Break(retried));
            }
            Err(error) if error.downcast_ref::<std::io::Error>().is_some() => return Err(error),
            Err(error) if tries_left > 0 && error.downcast_ref::<Refused>().is_none() => {
                retried.push(format!("{error:#}"));
                tries_left -= 1;
            }
            Err(error) => return Err(error),
        }
    }
    let mut record = combine(job, settings, runs);
    record.result.busy = is_busy;
    if is_busy && (settings.fails)(job, &record.result) {
        return Ok(ControlFlow::Break(retried));
    }
    Ok(ControlFlow::Continue((record, retried, is_calm)))
}

fn has_all_checks(run: &Run) -> bool {
    run.has_checks() && run.warnings.is_empty()
}

fn combine(job: &Job, settings: &Settings<'_>, mut runs: Vec<Run>) -> Record {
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
    let moved = runs.iter().find_map(|run| run.moved.as_deref());
    let moved = moved.map(|to| without_origin(&job.url, to).to_owned());
    let find = |fits: fn(&Run) -> bool| {
        let mut from = runs.iter().enumerate();
        from.find(|(_, run)| fits(run)).map(|(at, _)| at)
    };
    let checked = find(has_all_checks)
        .or_else(|| find(Run::has_checks))
        .unwrap_or_default();
    let mut warnings: Vec<String> = Vec::new();
    let mut requested: BTreeSet<String> = BTreeSet::new();
    let mut elsewhere: BTreeSet<String> = BTreeSet::new();
    for run in &mut runs {
        for warning in run.warnings.drain(..) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        requested.append(&mut run.requested);
        elsewhere.append(&mut run.elsewhere);
    }
    let mut typical = runs.get(nearest).cloned().unwrap_or_default();
    if let Some(run) = runs.get(checked).filter(|run| run.has_checks()) {
        typical.take_checks_of(run);
        for (category, score) in &run.measurement.scores {
            if category != PERFORMANCE {
                _ = median.scores.insert(category.clone(), *score);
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
            !record.result.busy || !(settings.quiet_only || (settings.fails)(job, &record.result))
        })?;
    Some(Done::Reused(Box::new(record.without_files())))
}

fn perform(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    machine: Machine,
    retried: Vec<String>,
) -> Result<ControlFlow<Vec<String>, Done>> {
    match measure(job, settings, worker, machine, retried) {
        Ok(ControlFlow::Break(retried)) => Ok(ControlFlow::Break(retried)),
        Ok(ControlFlow::Continue((record, retried, is_calm))) => {
            let mut is_saved = record.files.as_ref().is_some_and(|files| !files.is_empty());
            let store = store_for(job, settings);
            is_saved &= store.is_some();
            if let Some(store) = store
                && let Err(error) = store.save(&job.key(store), record.clone())
            {
                is_saved = false;
                progress(&format!(
                    "rasp audit: cannot keep the result of {}: {error:#}",
                    job.target
                ));
            }
            let record = Box::new(record.without_files());
            Ok(ControlFlow::Continue(Done::Measured {
                record,
                retried,
                is_calm,
                is_saved,
            }))
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => Err(error),
        Err(error) => Ok(ControlFlow::Continue(Done::Failed(format!("{error:#}")))),
    }
}

fn in_quiet(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
    retried: Vec<String>,
) -> Result<Done> {
    Ok(
        match perform(job, settings, worker, Machine::Quiet, retried)? {
            ControlFlow::Continue(done) => done,
            ControlFlow::Break(_) => Done::Failed("it was never measured in quiet".to_owned()),
        },
    )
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
        Done::Measured {
            record, retried, ..
        } => {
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

fn without_origin<'a>(url: &str, to: &'a str) -> &'a str {
    url::Url::parse(url)
        .ok()
        .map(|url| super::live::origin(&url))
        .and_then(|origin| to.strip_prefix(&origin))
        .filter(|path| path.starts_with('/'))
        .unwrap_or(to)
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
    let to = without_origin(url, to);
    Some(format!(
        "it ends on {to}, so the result would be that of another page; audit that one, exclude this one, or list it in allow-redirects under [audit.web]"
    ))
}

fn another_page_of(job: &Job, moved: Option<&str>, allowed: &PathGlobs) -> Option<String> {
    scored_another_page(&job.path, &job.url, moved?, allowed)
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
        if settings.keep_quiet
            && !done.is_busy()
            && let Some(job) = jobs.get(index)
        {
            drop(self.outcome.kept.insert(index, Kept::of(job, &done)));
        }
        self.place(jobs, index, done, settings);
    }

    fn enter_again(&mut self, jobs: &[Job], index: usize, done: Done, settings: &Settings<'_>) {
        self.finished += 1;
        self.place(jobs, index, done, settings);
    }

    fn place(&mut self, jobs: &[Job], index: usize, done: Done, settings: &Settings<'_>) {
        drop(self.early.insert(index, done));
        while let Some(done) = self.early.remove(&self.settled) {
            if let Some(job) = jobs.get(self.settled) {
                self.outcome.settle(job, done, settings.allow_redirects);
            }
            self.settled += 1;
        }
    }
}

impl Kept {
    fn of(job: &Job, done: &Done) -> Self {
        match done {
            Done::Reused(_) if job.folder.is_some() => Self::OnDisk { was_reused: true },
            Done::Measured { is_saved: true, .. } => Self::OnDisk { was_reused: false },
            done => Self::Here(done.clone()),
        }
    }

    fn take(self, job: &Job, settings: &Settings<'_>) -> Option<Done> {
        match self {
            Self::Here(done) => Some(done),
            Self::OnDisk { was_reused: true } => saved(job, settings),
            Self::OnDisk { was_reused: false } => match saved(job, settings)? {
                Done::Reused(record) => Some(Done::Measured {
                    record,
                    retried: Vec::new(),
                    is_calm: true,
                    is_saved: true,
                }),
                done => Some(done),
            },
        }
    }
}

impl Done {
    fn is_busy(&self) -> bool {
        match self {
            Self::Measured { record, .. } | Self::Reused(record) => record.result.busy,
            Self::Failed(_) => false,
        }
    }
}

impl Outcome {
    fn settle(&mut self, job: &Job, done: Done, allowed: &PathGlobs) {
        let record = match done {
            Done::Measured { record, .. } => record,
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
        if let Some(message) = another_page_of(job, result.moved.as_deref(), allowed) {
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

impl Kin {
    const fn is_calm(&self) -> bool {
        self.calm > 0 && self.calm >= self.disturbed
    }
}

#[derive(Default)]
struct Known<'a> {
    kin: BTreeMap<(&'a str, FormFactor), Kin>,
    all: BTreeMap<FormFactor, Kin>,
}

impl<'a> Known<'a> {
    fn is_calm(&self, job: &'a Job) -> bool {
        self.kin
            .get(&(job.group.as_str(), job.form_factor))
            .or_else(|| self.all.get(&job.form_factor))
            .is_some_and(Kin::is_calm)
    }

    fn learn(&mut self, job: &'a Job, calm: bool) {
        let kin = self.kin.entry((&job.group, job.form_factor)).or_default();
        let all = self.all.entry(job.form_factor).or_default();
        for known in [kin, all] {
            known.calm += usize::from(calm);
            known.disturbed += usize::from(!calm);
        }
    }

    fn take_samples(&self, jobs: &mut Vec<(usize, &'a Job)>, most: usize) -> Vec<(usize, &'a Job)> {
        let mut taken: BTreeSet<(FormFactor, &str)> = BTreeSet::new();
        let samples = jobs.extract_if(.., |(_, job)| {
            let kin = (job.form_factor, job.group.as_str());
            let asked = taken.iter().filter(|(on, _)| *on == job.form_factor);
            job.folder.is_some()
                && asked.count() < most
                && !self.kin.contains_key(&(kin.1, kin.0))
                && taken.insert(kin)
        });
        samples.collect()
    }
}

pub(crate) fn run(
    jobs: &[Job],
    settings: &Settings<'_>,
    before: BTreeMap<usize, Kept>,
) -> Result<Outcome> {
    let ledger = Mutex::new(Ledger::default());
    let enter = |index, done| lock(&ledger).enter(jobs, index, done, settings);
    let known: Mutex<Known<'_>> = Mutex::default();
    let quiet = settings.quiet_workers.min(settings.workers).max(1);
    let most = if settings.quiet_only {
        quiet
    } else {
        settings.workers.max(1)
    };
    let mut workers: Vec<Option<Worker>> = std::iter::repeat_with(|| None).take(most).collect();
    let numbered: Vec<(usize, &Job)> = jobs.iter().enumerate().collect();
    let before = Mutex::new(before);
    for batch in numbered.chunks(most * BATCH_PER_WORKER) {
        let unsaved = Mutex::new(Vec::new());
        spread(&mut workers, batch.to_vec(), |(index, job), _| {
            let kept = lock(&before).remove(&index);
            let is_new = kept.is_none();
            let done = kept.map_or_else(|| saved(job, settings), |kept| kept.take(job, settings));
            match done {
                Some(done) if is_new => enter(index, done),
                Some(done) => lock(&ledger).enter_again(jobs, index, done, settings),
                None => lock(&unsaved).push((index, job)),
            }
            Ok(())
        })?;
        let mut unsaved = unsaved.into_inner().unwrap_or_else(PoisonError::into_inner);
        unsaved.sort_by_key(|(index, _)| *index);
        let later = Mutex::new(Vec::new());
        let local = unsaved.iter().filter(|(_, job)| job.folder.is_some());
        let was_busy = local.count().min(most) > quiet;
        if was_busy {
            let samples = lock(&known).take_samples(&mut unsaved, SAMPLES_PER_WORKER * quiet);
            let few = workers.get_mut(..quiet).unwrap_or_default();
            spread(few, samples, |(index, job), worker| {
                let done = in_quiet(job, settings, worker, Vec::new())?;
                if let Done::Measured { is_calm, .. } = &done {
                    lock(&known).learn(job, *is_calm);
                }
                enter(index, done);
                Ok(())
            })?;
            spread(&mut workers, unsaved, |(index, job), worker| {
                if job.folder.is_none() || !lock(&known).is_calm(job) {
                    lock(&later).push((index, job, Vec::new()));
                    return Ok(());
                }
                match perform(job, settings, worker, Machine::Busy, Vec::new())? {
                    ControlFlow::Continue(done) => {
                        lock(&known).learn(job, true);
                        enter(index, done);
                    }
                    ControlFlow::Break(retried) => {
                        lock(&known).learn(job, false);
                        lock(&later).push((index, job, retried));
                    }
                }
                Ok(())
            })?;
        } else {
            let first = |(index, job)| (index, job, Vec::new());
            lock(&later).extend(unsaved.into_iter().map(first));
        }
        let mut later = later.into_inner().unwrap_or_else(PoisonError::into_inner);
        later.sort_by_key(|(index, ..)| *index);
        if was_busy && !later.is_empty() {
            progress(&format!(
                "rasp audit: measuring {} with fewer pages at a time",
                plural(later.len(), "result")
            ));
        }
        if later.iter().any(|(_, _, retried)| !retried.is_empty()) {
            workers
                .iter_mut()
                .skip(quiet)
                .for_each(|worker| *worker = None);
        }
        let few = workers.get_mut(..quiet).unwrap_or_default();
        spread(few, later, |(index, job, retried), worker| {
            enter(index, in_quiet(job, settings, worker, retried)?);
            Ok(())
        })?;
    }
    Ok(ledger
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .outcome)
}

pub(crate) struct Leftovers {
    store: Store,
    live: Vec<String>,
}

impl Leftovers {
    pub(crate) fn new(store: Store, jobs: &[Job]) -> Self {
        let live = jobs.iter().filter(|job| job.folder.is_none());
        Self {
            live: live.map(|job| job.key(&store)).collect(),
            store,
        }
    }

    pub(crate) fn tidy(&self) {
        self.live.iter().for_each(|key| self.store.forget(key));
        self.store.tidy();
    }
}

#[cfg(test)]
mod tests {
    use super::{Done, Folder, FormFactor, Job, Kept, Known, Record};

    fn page(group: &str) -> Job {
        Job {
            target: "/".to_owned(),
            name: None,
            group: group.to_owned(),
            path: "/".to_owned(),
            url: "http://a.test/".to_owned(),
            address: "/".to_owned(),
            form_factor: FormFactor::Mobile,
            folder: Some(Folder {
                dir: "dist".into(),
                mount: String::new(),
            }),
        }
    }

    #[test]
    fn one_page_of_each_group_tells_whether_the_others_may_be_audited_at_once() {
        let (busy, calm, other) = (page("/app/*"), page("/docs/*"), page("/blog/*"));
        let wide = Job {
            form_factor: FormFactor::Desktop,
            ..page("/app/*")
        };
        let mut known = Known::default();
        let all = [&busy, &busy, &calm, &calm, &other, &wide];
        let mut jobs: Vec<(usize, &Job)> = all.into_iter().enumerate().collect();
        let positions = |jobs: &[(usize, &Job)]| jobs.iter().map(|(at, _)| *at).collect::<Vec<_>>();
        let samples = known.take_samples(&mut jobs, 2);
        assert_eq!(positions(&samples), [0, 2, 5], "2 for each form factor");
        assert_eq!(positions(&jobs), [1, 3, 4]);
        assert!(!known.is_calm(&other), "nothing is known yet");
        known.learn(&busy, false);
        assert!(!known.is_calm(&other), "the site is not calm");
        known.learn(&calm, true);
        assert!(!known.is_calm(&busy));
        assert!(known.is_calm(&other), "half of the site is calm");
        known.learn(&calm, false);
        assert!(known.is_calm(&calm), "one disturbed page is no rule");
        known.learn(&calm, false);
        assert!(!known.is_calm(&calm));
        known.learn(&other, false);
        assert!(!known.is_calm(&other));
        let samples = known.take_samples(&mut vec![(6, &calm), (7, &other)], 2);
        assert!(samples.is_empty(), "both groups are known");
    }

    #[test]
    fn a_result_that_is_on_disk_is_not_held_in_memory_too() {
        let folder = page("/docs/*");
        let live = Job {
            folder: None,
            ..page("/docs/*")
        };
        let measured = |is_saved| Done::Measured {
            record: Box::default(),
            retried: Vec::new(),
            is_calm: true,
            is_saved,
        };
        let reused = Done::Reused(Box::<Record>::default());
        let kept = |job, done: &Done| match Kept::of(job, done) {
            Kept::Here(_) => "here",
            Kept::OnDisk { was_reused: true } => "reused",
            Kept::OnDisk { was_reused: false } => "measured",
        };
        assert_eq!(kept(&folder, &reused), "reused");
        assert_eq!(kept(&folder, &measured(true)), "measured");
        assert_eq!(kept(&folder, &measured(false)), "here");
        assert_eq!(kept(&folder, &Done::Failed(String::new())), "here");
        assert_eq!(kept(&live, &reused), "here", "a live page is asked once");
    }
}
