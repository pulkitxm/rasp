use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::Result;

use super::budget::{Finding, MeasuredAgain, TargetResult};
use super::config::FormFactor;
use super::discover::Folder;
use super::judge::Limits;
use super::lighthouse::{self, Measurement, Options, Refused, Run};
use super::live::Headers;
use super::pages::PathGlobs;
use super::problem::Audits;
use super::store::{Record, Store, changed_since, file_print};
use super::summary::Failure;
use super::worker::Worker;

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
    pub(crate) allow_redirects: &'a PathGlobs,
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

fn performance(measurement: &Measurement) -> f64 {
    measurement
        .scores
        .get("performance")
        .copied()
        .unwrap_or(0.0)
}

fn measure(
    job: &Job,
    settings: &Settings<'_>,
    worker: &mut Option<Worker>,
) -> Result<(Record, Vec<String>)> {
    let started = SystemTime::now();
    let mut runs: Vec<Run> = Vec::new();
    let mut retried = Vec::new();
    while runs.len() < settings.runs {
        match lighthouse::run_once(worker, &settings.lighthouse, &job.url, job.form_factor) {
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
    let mut elsewhere: BTreeSet<String> = BTreeSet::new();
    let moved = runs.iter().find_map(|run| run.moved.clone());
    for run in &mut runs {
        add_new(&mut warnings, std::mem::take(&mut run.warnings));
        requested.append(&mut run.requested);
        elsewhere.append(&mut run.elsewhere);
    }
    let samples: Vec<Measurement> = runs.iter().map(|run| run.measurement.clone()).collect();
    let median = lighthouse::median(&samples);
    let middle = performance(&median);
    let typical = runs
        .into_iter()
        .min_by(|a, b| {
            let distance = |run: &Run| (performance(&run.measurement) - middle).abs();
            distance(a).total_cmp(&distance(b))
        })
        .unwrap_or_default();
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
            .map(|address| (address.clone(), file_print(folder, address)))
            .collect()
    });
    let record = Record {
        saved: 0,
        files,
        elsewhere: prints.unwrap_or_default(),
        audits: typical.audits,
        result: TargetResult {
            target: job.target.clone(),
            form_factor: job.form_factor,
            runs: samples.len(),
            median,
            moved,
            warnings,
            problems: typical.problems,
            ..TargetResult::default()
        },
        samples,
    };
    Ok((record, retried))
}

fn add_new(warnings: &mut Vec<String>, more: Vec<String>) {
    for warning in more {
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
}

fn union<T: PartialEq>(
    mut first: BTreeMap<String, T>,
    second: BTreeMap<String, T>,
) -> Option<BTreeMap<String, T>> {
    for (key, value) in second {
        if first.get(&key).is_some_and(|known| *known != value) {
            return None;
        }
        drop(first.insert(key, value));
    }
    Some(first)
}

fn combined(first: Record, second: Record, because: Vec<String>) -> Record {
    let mut samples = first.samples;
    samples.extend(second.samples);
    let median = lighthouse::median(&samples);
    let elsewhere = union(first.elsewhere, second.elsewhere);
    let files = first.files.zip(second.files).map(|(a, b)| {
        if a.is_empty() || b.is_empty() || elsewhere.is_none() {
            return BTreeMap::new();
        }
        union(a, b).unwrap_or_default()
    });
    let distance =
        |result: &TargetResult| (performance(&result.median) - performance(&median)).abs();
    let (mut one, two) = (first.result, second.result);
    let measured_again = MeasuredAgain {
        because,
        measurements: [one.median.clone(), two.median.clone()],
    };
    if distance(&two) < distance(&one) {
        one.problems = two.problems;
    }
    add_new(&mut one.warnings, two.warnings);
    let mut audits = first.audits;
    audits.extend(second.audits);
    Record {
        saved: 0,
        files,
        elsewhere: elsewhere.unwrap_or_default(),
        audits,
        result: TargetResult {
            runs: samples.len(),
            median,
            moved: one.moved.or(two.moved),
            measured_again: Some(measured_again),
            ..one
        },
        samples,
    }
}

fn unsure(job: &Job, settings: &Settings<'_>, result: &TargetResult) -> Vec<Finding> {
    let another = result
        .moved
        .as_deref()
        .and_then(|to| scored_another_page(&job.path, &job.url, to, settings.allow_redirects));
    if result.measured_again.is_some() || another.is_some() {
        return Vec::new();
    }
    job.limits.timing_failures(result)
}

fn save(job: &Job, store: Option<&Store>, record: &Record) {
    if let Some(store) = store
        && let Err(error) = store.save(&job.key(store), record.clone())
    {
        progress(&format!(
            "rasp audit: cannot keep the result of {}: {error:#}",
            job.target
        ));
    }
}

fn perform(job: &Job, settings: &Settings<'_>, worker: &mut Option<Worker>) -> Result<Done> {
    let store = settings
        .store
        .filter(|_| job.folder.is_some() || settings.lighthouse.headers.is_empty());
    let saved = store.and_then(|store| store.load(&job.key(store), job.folder.as_ref()));
    let reused = saved.is_some();
    let (first, mut retried) = match saved {
        Some(record) => (record, Vec::new()),
        None => match measure(job, settings, worker) {
            Ok((record, retried)) => {
                save(job, store, &record);
                (record, retried)
            }
            Err(error) if error.downcast_ref::<std::io::Error>().is_some() => return Err(error),
            Err(error) => return Ok(Done::Failed(format!("{error:#}"))),
        },
    };
    let done = |record: Record, retried: Vec<String>, reused: bool| {
        let record = Box::new(record.without_files());
        if reused {
            Done::Reused(record)
        } else {
            Done::Measured(record, retried)
        }
    };
    let failures = unsure(job, settings, &first.result);
    if failures.is_empty() {
        return Ok(done(first, retried, reused));
    }
    let say = |line: &str| progress(&settings.lighthouse.headers.redact(line));
    let (last, messages): (_, Vec<&str>) = (
        if reused { "saved" } else { "first" },
        failures.iter().map(|f| f.message.as_str()).collect(),
    );
    say(&format!(
        "rasp audit: {} is measured again, because its {last} result failed: {}",
        job.label(),
        messages.join("; ")
    ));
    match measure(job, settings, worker) {
        Ok((second, more)) => {
            retried.extend(more);
            let because = failures.into_iter().map(|failure| failure.key).collect();
            let record = combined(first, second, because);
            save(job, store, &record);
            Ok(done(record, retried, false))
        }
        Err(error) => {
            say(&format!(
                "rasp audit: {} could not be measured again, so its {last} result counts: {}",
                job.label(),
                in_short(&format!("{error:#}"))
            ));
            Ok(done(first, retried, reused))
        }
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

pub(crate) fn run(jobs: &[Job], settings: &Settings<'_>) -> Result<Outcome> {
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let finished = Mutex::new(Vec::with_capacity(jobs.len()));
    let broken = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..settings.workers.clamp(1, jobs.len().max(1)) {
            drop(scope.spawn(|| {
                let mut worker = None;
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else {
                        break;
                    };
                    match perform(job, settings, &mut worker) {
                        Ok(done) => {
                            let mut finished = lock(&finished);
                            tell(
                                job,
                                &done,
                                finished.len() + 1,
                                jobs.len(),
                                settings.lighthouse.headers,
                            );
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
            .and_then(|to| scored_another_page(&job.path, &job.url, to, settings.allow_redirects))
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
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{Done, Job, Options, PathGlobs, Settings, combined, perform, unsure};
    use crate::audit::budget::{MeasuredAgain, TargetResult};
    use crate::audit::config::{Budgets, FormFactor, Regression};
    use crate::audit::discover::Folder;
    use crate::audit::judge::Limits;
    use crate::audit::lighthouse::{Measurement, Resource, median};
    use crate::audit::live::Headers;
    use crate::audit::problem::Problem;
    use crate::audit::runtime::{Engine, Runtime};
    use crate::audit::store::{Record, Store, file_print};

    fn scored(performance: f64) -> Measurement {
        Measurement {
            scores: [("performance".to_owned(), performance)].into(),
            ..Measurement::default()
        }
    }

    fn strict() -> Limits {
        Limits {
            budgets: Budgets {
                performance: Some(0.95),
                ..Budgets::default()
            },
            ..Limits::default()
        }
    }

    fn job(root: &Path, limits: Limits) -> Job {
        Job {
            target: "/".to_owned(),
            name: None,
            group: String::new(),
            path: "/".to_owned(),
            url: "http://127.0.0.1:1/".to_owned(),
            address: root.display().to_string(),
            form_factor: FormFactor::Mobile,
            folder: Some(Folder {
                dir: root.to_path_buf(),
                mount: String::new(),
            }),
            limits,
        }
    }

    fn with_settings<T>(root: &Path, act: impl FnOnce(&Settings<'_>, &Store) -> T) -> T {
        let runtime = Runtime {
            chrome: root.join("no-chrome"),
            chrome_label: "Chrome".to_owned(),
            engine: Engine::Program(root.join("no-lighthouse")),
            lighthouse_label: "Lighthouse 1".to_owned(),
        };
        let store = Store::open(root, &runtime, 1);
        let settings = Settings {
            lighthouse: Options {
                runtime: &runtime,
                headers: &Headers::default(),
                timeout: Duration::from_secs(5),
            },
            runs: 1,
            workers: 1,
            store: Some(&store),
            allow_redirects: &PathGlobs::default(),
        };
        act(&settings, &store)
    }

    fn again(median: Measurement, limits: Limits) -> Vec<String> {
        let result = TargetResult {
            median,
            ..TargetResult::default()
        };
        again_for(&result, limits)
    }

    fn again_for(result: &TargetResult, limits: Limits) -> Vec<String> {
        with_settings(Path::new("/nowhere"), |settings, _| {
            unsure(&job(Path::new("/nowhere"), limits), settings, result)
                .into_iter()
                .map(|finding| finding.key)
                .collect()
        })
    }

    #[test]
    fn a_result_is_measured_again_only_when_it_fails() {
        let limits = || {
            let mut limits = strict();
            limits.budgets.inp = Some(200.0);
            limits
        };
        assert_eq!(again(scored(0.94), limits()), ["performance"], "below");
        assert!(again(scored(0.95), limits()).is_empty(), "INP has no value");
        assert!(again(scored(1.0), limits()).is_empty(), "above");
        assert!(again(scored(0.1), Limits::default()).is_empty(), "no limit");
        assert_eq!(again(Measurement::default(), limits()), ["performance"]);
    }

    #[test]
    fn only_values_that_depend_on_timing_are_measured_again() {
        let budgets: Budgets = toml::from_str(
            "performance = 1\naccessibility = 1\nbest-practices = 1\nseo = 1\nlcp = 1\ncls = 1\ntbt = 1\nfcp = 1\nsi = 1\nresources = { script = { size = 1, count = 1 } }\n",
        )
        .unwrap();
        let of = |keys: &[&str], value: f64| -> BTreeMap<String, f64> {
            keys.iter().map(|key| ((*key).to_owned(), value)).collect()
        };
        let measured = Measurement {
            scores: of(
                &["performance", "accessibility", "best-practices", "seo"],
                0.5,
            ),
            metrics: of(&["lcp", "cls", "tbt", "fcp", "si"], 2.0),
            resources: [(
                "script".to_owned(),
                Resource {
                    size: 2.0,
                    count: 2.0,
                },
            )]
            .into(),
        };
        let limits = Limits {
            budgets,
            ..Limits::default()
        };
        let result = TargetResult {
            median: measured.clone(),
            ..TargetResult::default()
        };
        assert_eq!(limits.findings(&result).len(), 11);
        let mut keys = again(measured, limits);
        keys.sort_unstable();
        assert_eq!(keys, ["cls", "fcp", "lcp", "performance", "si", "tbt"]);
    }

    #[test]
    fn a_budget_of_the_other_form_factor_does_not_count() {
        let own = || Some(Box::new(strict().budgets));
        let desktop = Limits {
            budgets: Budgets {
                desktop: own(),
                ..Budgets::default()
            },
            ..Limits::default()
        };
        assert!(again(scored(0.9), desktop).is_empty(), "a mobile result");
        let mobile = Limits {
            budgets: Budgets {
                mobile: own(),
                ..Budgets::default()
            },
            ..Limits::default()
        };
        assert_eq!(again(scored(0.9), mobile), ["performance"]);
    }

    #[test]
    fn a_result_that_regressed_is_measured_again() {
        let limits = || Limits {
            before: Some(scored(1.0)),
            regression: Regression::default(),
            ..Limits::default()
        };
        assert_eq!(again(scored(0.94), limits()), ["performance"], "6 points");
        assert!(again(scored(0.95), limits()).is_empty(), "5 are allowed");
    }

    #[test]
    fn a_result_of_two_measurements_or_of_another_page_is_final() {
        let failed = TargetResult {
            median: scored(0.5),
            ..TargetResult::default()
        };
        assert_eq!(again_for(&failed, strict()), ["performance"]);
        let twice = TargetResult {
            measured_again: Some(MeasuredAgain::default()),
            ..failed.clone()
        };
        assert!(again_for(&twice, strict()).is_empty(), "twice");
        let moved = TargetResult {
            moved: Some("http://127.0.0.1:1/login/".to_owned()),
            ..failed
        };
        assert!(again_for(&moved, strict()).is_empty(), "moved");
    }

    fn record(scores: &[f64], files: &[(&str, &str)]) -> Record {
        let samples: Vec<Measurement> = scores.iter().copied().map(scored).collect();
        Record {
            files: Some(
                files
                    .iter()
                    .map(|(path, print)| ((*path).to_owned(), Some((*print).to_owned())))
                    .collect(),
            ),
            result: TargetResult {
                runs: samples.len(),
                median: median(&samples),
                problems: vec![Problem {
                    audit: format!("{scores:?}"),
                    ..Problem::default()
                }],
                warnings: vec!["same".to_owned(), format!("{scores:?}")],
                ..TargetResult::default()
            },
            samples,
            ..Record::default()
        }
    }

    #[test]
    fn two_measurements_count_as_one_with_all_runs() {
        let page = [("/", "one")];
        let first = record(&[0.5, 0.6, 0.9], &page);
        let second = record(&[0.7, 0.8, 1.0], &[("/", "one"), ("/late.js", "two")]);
        let both = combined(first, second, vec!["performance".to_owned()]);
        assert_eq!(both.result.median, scored(0.75), "not 0.7 of the medians");
        assert_eq!(both.result.runs, 6);
        assert_eq!(both.samples.len(), 6);
        let kept = both.result.measured_again.unwrap();
        assert_eq!(kept.measurements, [scored(0.6), scored(0.8)]);
        assert_eq!(both.files.unwrap().len(), 2, "every file either one loaded");
        assert_eq!(both.result.problems[0].audit, "[0.7, 0.8, 1.0]", "nearest");
        assert_eq!(
            both.result.warnings,
            ["same", "[0.5, 0.6, 0.9]", "[0.7, 0.8, 1.0]"]
        );
    }

    #[test]
    fn a_page_that_changed_between_two_measurements_is_not_kept() {
        let files = |a: &[(&str, &str)], b: &[(&str, &str)]| {
            combined(record(&[0.5], a), record(&[1.0], b), Vec::new()).files
        };
        let (old, new) = ([("/", "one")], [("/", "two")]);
        assert_eq!(files(&old, &old).unwrap().len(), 1);
        assert_eq!(files(&old, &new).unwrap().len(), 0, "another content");
        assert_eq!(files(&[], &new).unwrap().len(), 0, "changed in the first");
        assert_eq!(files(&old, &[]).unwrap().len(), 0, "changed in the second");
        let mut first = record(&[0.5], &old);
        let mut second = record(&[1.0], &old);
        let from = |print: &str| [("https://cdn.test/a.js".to_owned(), print.to_owned())].into();
        first.elsewhere = from("one");
        second.elsewhere = from("two");
        let both = combined(first, second, Vec::new());
        assert_eq!(both.files.unwrap().len(), 0, "another server");
        let live = |scores: &[f64]| Record {
            files: None,
            ..record(scores, &[])
        };
        assert_eq!(combined(live(&[0.5]), live(&[1.0]), Vec::new()).files, None);
    }

    #[test]
    fn a_value_that_only_one_measurement_has_still_counts() {
        let slow = Measurement {
            metrics: [("lcp".to_owned(), 9000.0)].into(),
            ..scored(0.5)
        };
        let mut first = record(&[0.5], &[]);
        first.samples = vec![slow.clone()];
        first.result.median = slow;
        let both = combined(first, record(&[0.5], &[]), vec!["lcp".to_owned()]);
        assert_eq!(both.result.median.metrics["lcp"], 9000.0);
    }

    #[test]
    fn a_saved_failure_stays_when_lighthouse_cannot_start() {
        let dir = tempfile::tempdir().unwrap();
        let root: PathBuf = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("index.html"), "one").unwrap();
        let job = job(&root, strict());
        with_settings(&root, |settings, store| {
            assert!(perform(&job, settings, &mut None).is_err(), "nothing saved");
            let folder = job.folder.as_ref().unwrap();
            let saved = Record {
                files: Some([("/".to_owned(), file_print(folder, "/"))].into()),
                ..record(&[0.5], &[])
            };
            store.save(&job.key(store), saved).unwrap();
            let Ok(Done::Reused(kept)) = perform(&job, settings, &mut None) else {
                panic!("the saved failure is lost");
            };
            assert_eq!(kept.result.median, scored(0.5));
            assert_eq!(kept.result.measured_again, None, "still to be confirmed");
        });
    }
}
