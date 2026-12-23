use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::Result;

use super::budget::{Finding, TargetResult};
use super::config::FormFactor;
use super::discover::Folder;
use super::judge::Limits;
use super::lighthouse::{self, Options, Refused, Run};
use super::live::Headers;
use super::problem::Audits;
use super::store::{Record, Store, changed_since, file_print};
use super::summary::Failure;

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
    pub(crate) limits: Limits,
}

impl Job {
    fn key(&self, store: &Store) -> String {
        store.key(&self.address, self.form_factor.name())
    }

    fn label(&self) -> String {
        super::budget::result_key(&self.target, self.form_factor)
    }
}

#[derive(Debug)]
pub(crate) struct Settings<'a> {
    pub(crate) lighthouse: Options<'a>,
    pub(crate) runs: usize,
    pub(crate) workers: usize,
    pub(crate) store: Option<&'a Store>,
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) results: Vec<TargetResult>,
    pub(crate) failed: Vec<Failure>,
    pub(crate) audits: Audits,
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

fn measure(job: &Job, settings: &Settings<'_>) -> Result<(Record, Vec<String>)> {
    let started = SystemTime::now();
    let mut runs: Vec<Run> = Vec::new();
    let mut retried = Vec::new();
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
        match lighthouse::run_once(&options, &job.url, job.form_factor) {
            Ok(run) => runs.push(run),
            Err(error)
                if retried.is_empty()
                    && error.downcast_ref::<Refused>().is_none()
                    && error.downcast_ref::<std::io::Error>().is_none() =>
            {
                retried.push(format!("{error:#}"));
            }
            Err(error) => return Err(error),
        }
    }
    let mut warnings: Vec<String> = Vec::new();
    let mut requested: BTreeSet<String> = BTreeSet::new();
    let moved = runs.iter().find_map(|run| run.moved.clone());
    for run in &mut runs {
        for warning in run.warnings.drain(..) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        requested.append(&mut run.requested);
    }
    let measurements: Vec<_> = runs.iter().map(|run| run.measurement.clone()).collect();
    let median = lighthouse::median(&measurements);
    let performance =
        |scores: &BTreeMap<String, f64>| scores.get("performance").copied().unwrap_or(0.0);
    let middle = performance(&median.scores);
    let typical = runs
        .into_iter()
        .min_by(|a, b| {
            let distance = |run: &Run| (performance(&run.measurement.scores) - middle).abs();
            distance(a).total_cmp(&distance(b))
        })
        .unwrap_or_default();
    let files = job.folder.as_ref().map(|folder| {
        requested.extend(ALWAYS_READ.map(|path| format!("{}{path}", folder.mount)));
        requested.extend(url::Url::parse(&job.url).map(|url| url.path().to_owned()));
        if requested
            .iter()
            .any(|address| changed_since(folder, address, started))
        {
            return BTreeMap::new();
        }
        requested
            .iter()
            .map(|address| (address.clone(), file_print(folder, address)))
            .collect()
    });
    let record = Record {
        saved: 0,
        files,
        audits: typical.audits,
        result: TargetResult {
            target: job.target.clone(),
            form_factor: job.form_factor,
            runs: settings.runs,
            median,
            moved,
            warnings,
            problems: typical.problems,
            ..TargetResult::default()
        },
    };
    Ok((record, retried))
}

fn say_again(job: &Job, failures: &[Finding], last: &str) {
    let reasons: Vec<&str> = failures
        .iter()
        .map(|failure| failure.message.as_str())
        .collect();
    progress(&format!(
        "rasp audit: {} is measured again, because {last} failed: {}",
        job.label(),
        reasons.join("; ")
    ));
}

fn settle(job: &Job, first: Record, failures: Vec<Finding>, mut second: Record) -> Record {
    if !failures
        .iter()
        .all(|failure| second.result.measured(&failure.key))
    {
        progress(&format!(
            "rasp audit: {} got no value for what failed before, so the earlier result counts",
            job.label()
        ));
        return first;
    }
    if second.result.measured_again.is_empty() {
        second.result.measured_again = failures;
    }
    second
}

fn measure_until_sure(job: &Job, settings: &Settings<'_>) -> Result<(Record, Vec<String>)> {
    let (first, mut retried) = measure(job, settings)?;
    let failures = job.limits.failures(&first.result);
    if failures.is_empty() {
        return Ok((first, retried));
    }
    say_again(job, &failures, "the first measurement");
    match measure(job, settings) {
        Ok((second, more)) => {
            retried.extend(more);
            Ok((settle(job, first, failures, second), retried))
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => Err(error),
        Err(error) => {
            progress(&format!(
                "rasp audit: {} could not be measured again, so its first measurement counts: {}",
                job.label(),
                in_short(&format!("{error:#}"))
            ));
            Ok((first, retried))
        }
    }
}

fn perform(job: &Job, settings: &Settings<'_>) -> Result<Done> {
    let store = settings
        .store
        .filter(|_| job.folder.is_some() || settings.lighthouse.headers.is_empty());
    let saved = store.and_then(|store| store.load(&job.key(store), job.folder.as_ref()));
    let failed_before = if let Some(mut record) = saved {
        record.result.target.clone_from(&job.target);
        if job.folder.is_some() {
            record.result.measured_again.clear();
        }
        let failures = job.limits.failures(&record.result);
        if failures.is_empty() {
            return Ok(Done::Reused(Box::new(record)));
        }
        say_again(job, &failures, "the saved result");
        Some((record, failures))
    } else {
        None
    };
    match measure_until_sure(job, settings) {
        Ok((mut record, retried)) => {
            if let Some((before, failures)) = failed_before {
                record = settle(job, before, failures, record);
            }
            if let Some(store) = store
                && let Err(error) = store.save(&job.key(store), record.clone())
            {
                progress(&format!(
                    "rasp audit: cannot keep the result of {}: {error:#}",
                    job.target
                ));
            }
            Ok(Done::Measured(Box::new(record), retried))
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => Err(error),
        Err(error) => Ok(Done::Failed(format!("{error:#}"))),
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

fn tell(job: &Job, done: &Done, finished: usize, total: usize) {
    let page = job.label();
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
        form_factor: job.form_factor,
        message,
    }
}

fn scored_another_page(job: &Job, to: &str, alone: bool) -> Option<String> {
    let another_site = match (url::Url::parse(&job.url), url::Url::parse(to)) {
        (Ok(asked), Ok(shown)) => !super::live::same_site(&asked, &shown),
        _ => true,
    };
    if !another_site && job.folder.is_some() {
        return None;
    }
    if !another_site && alone {
        progress(&format!(
            "rasp audit: {} redirects to {to}, and the scores are those of that page",
            job.target
        ));
        return None;
    }
    Some(format!(
        "it redirects to {to}, so the scores would be those of another page; audit that address, or exclude this one"
    ))
}

pub(crate) fn run(jobs: &[Job], settings: &Settings<'_>) -> Result<Outcome> {
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let finished = Mutex::new(Vec::with_capacity(jobs.len()));
    let broken = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..settings.workers.clamp(1, jobs.len().max(1)) {
            drop(scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else {
                        break;
                    };
                    match perform(job, settings) {
                        Ok(done) => {
                            let mut finished = lock(&finished);
                            tell(job, &done, finished.len() + 1, jobs.len());
                            finished.push((index, done));
                        }
                        Err(error) => {
                            stop.store(true, Ordering::Relaxed);
                            _ = lock(&broken).get_or_insert(error);
                        }
                    }
                }
            }));
        }
    });
    if let Some(error) = broken.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(error);
    }
    let mut finished = finished
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    finished.sort_by_key(|(index, _)| *index);
    let mut outcome = Outcome::default();
    let alone = jobs
        .windows(2)
        .all(|two| matches!(two, [a, b] if a.target == b.target));
    for (index, done) in finished {
        let Some(job) = jobs.get(index) else {
            continue;
        };
        let record = match done {
            Done::Measured(record, _) => record,
            Done::Reused(record) => {
                if job.folder.is_some() {
                    outcome.reused += 1;
                } else {
                    outcome.resumed += 1;
                }
                record
            }
            Done::Failed(message) => {
                outcome.failed.push(failure(job, message));
                continue;
            }
        };
        let Record { result, audits, .. } = *record;
        if let Some(message) = result
            .moved
            .as_deref()
            .and_then(|to| scored_another_page(job, to, alone))
        {
            outcome.failed.push(failure(job, message));
            continue;
        }
        outcome.audits.extend(audits);
        outcome.results.push(TargetResult {
            target: job.target.clone(),
            name: job.name.clone(),
            path: job.path.clone(),
            group: job.group.clone(),
            url: job.url.clone(),
            ..result
        });
    }
    if let Some(store) = settings.store {
        jobs.iter()
            .filter(|job| job.folder.is_none())
            .for_each(|job| store.forget(&job.key(store)));
        store.tidy();
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::time::Duration;

    use super::{Done, Job, Options, Settings, perform};
    use crate::audit::budget::TargetResult;
    use crate::audit::config::{Budgets, FormFactor, Regression};
    use crate::audit::discover::Folder;
    use crate::audit::judge::Limits;
    use crate::audit::lighthouse::Measurement;
    use crate::audit::live::Headers;
    use crate::audit::runtime::Runtime;
    use crate::audit::store::{Record, Store, file_print};

    fn scored(performance: f64) -> Measurement {
        Measurement {
            scores: [("performance".to_owned(), performance)].into(),
            ..Measurement::default()
        }
    }

    fn reused(saved: f64, limits: Limits) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("index.html"), "one").unwrap();
        let folder = Folder {
            dir: root.clone(),
            mount: String::new(),
        };
        let runtime = Runtime {
            chrome: root.join("no-chrome"),
            chrome_label: "Chrome".to_owned(),
            lighthouse: vec![OsString::from(root.join("no-lighthouse"))],
            lighthouse_label: "Lighthouse 1".to_owned(),
        };
        let store = Store::open(&root, &runtime, 1);
        let job = Job {
            target: "/".to_owned(),
            name: None,
            group: String::new(),
            path: "/".to_owned(),
            url: "http://127.0.0.1:1/".to_owned(),
            address: root.display().to_string(),
            form_factor: FormFactor::Mobile,
            folder: Some(folder.clone()),
            limits,
        };
        let record = Record {
            files: Some(BTreeMap::from([("/".to_owned(), file_print(&folder, "/"))])),
            result: TargetResult {
                median: scored(saved),
                ..TargetResult::default()
            },
            ..Record::default()
        };
        store.save(&job.key(&store), record).unwrap();
        let settings = Settings {
            lighthouse: Options {
                runtime: &runtime,
                headers: &Headers::default(),
                timeout: Duration::from_secs(5),
            },
            runs: 1,
            workers: 1,
            store: Some(&store),
        };
        match perform(&job, &settings) {
            Ok(Done::Reused(record)) => {
                assert_eq!(record.result.median, scored(saved));
                true
            }
            Ok(_) => panic!("there is no Lighthouse to measure with"),
            Err(error) => {
                assert!(
                    format!("{error:#}").contains("cannot start Lighthouse"),
                    "{error:#}"
                );
                false
            }
        }
    }

    #[test]
    fn a_saved_result_is_reused_only_while_it_passes_its_budgets() {
        let limits = || Limits {
            budgets: Budgets {
                performance: Some(0.95),
                inp: Some(200.0),
                ..Budgets::default()
            },
            ..Limits::default()
        };
        assert!(!reused(0.94, limits()), "below");
        assert!(reused(0.95, limits()), "at, and INP is never measured");
        assert!(reused(1.0, limits()), "above");
        assert!(reused(0.1, Limits::default()), "no budget");
    }

    #[test]
    fn a_budget_of_the_other_form_factor_does_not_count() {
        let strict = Budgets {
            performance: Some(0.99),
            ..Budgets::default()
        };
        let desktop = Limits {
            budgets: Budgets {
                desktop: Some(Box::new(strict.clone())),
                ..Budgets::default()
            },
            ..Limits::default()
        };
        assert!(reused(0.95, desktop), "a mobile result");
        let mobile = Limits {
            budgets: Budgets {
                mobile: Some(Box::new(strict)),
                ..Budgets::default()
            },
            ..Limits::default()
        };
        assert!(!reused(0.95, mobile), "a mobile result");
    }

    #[test]
    fn a_saved_result_that_regressed_is_measured_again() {
        let limits = || Limits {
            before: Some(scored(1.0)),
            regression: Regression::default(),
            ..Limits::default()
        };
        assert!(!reused(0.94, limits()), "6 points lower");
        assert!(reused(0.95, limits()), "5 points are allowed");
    }
}
