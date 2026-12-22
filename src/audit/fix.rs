use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::assets::Assets;
use super::budget::TargetResult;
use super::checks::redirects;
use super::config::{StaticConfig, WebConfig};
use super::detail::Detail;
use super::markup::Dialect;
use super::measured::{Seen, element_at};
use super::origin::{Facts, Folder, build_command, classify};
use super::page::Page;
use super::plan::{Fix, Ground, Kept, Plan, Planner, State};
use super::problem::{Judge, Problem, fix_for, static_name};
use super::proof::{Files, Measure, Trial, write};
use super::remedies::{Advice, Doctor, Kind};
use super::site::Site;
use super::sources::{Place, Sources};
use super::static_audit::{Found, rule_description};
use crate::diagnostic::Severity;

const ROUNDS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Look,
    Diff { allow_unsafe: bool },
    Write { allow_unsafe: bool },
}

impl Mode {
    const fn allows_unsafe(self) -> bool {
        match self {
            Self::Look => true,
            Self::Diff { allow_unsafe } | Self::Write { allow_unsafe } => allow_unsafe,
        }
    }
}

pub(crate) struct Case<'a> {
    pub(crate) root: &'a Path,
    pub(crate) folder: Option<&'a Path>,
    pub(crate) urls: Vec<(String, String)>,
    pub(crate) others: Vec<PathBuf>,
    pub(crate) web: &'a WebConfig,
    pub(crate) mode: Mode,
    pub(crate) found: Vec<Found>,
    pub(crate) results: Vec<TargetResult>,
    pub(crate) measure: &'a Measure<'a>,
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) found: Vec<Found>,
    pub(crate) results: Vec<TargetResult>,
    pub(crate) before: Vec<TargetResult>,
    pub(crate) fixes: Vec<Fix>,
    pub(crate) problems: Vec<Problem>,
    pub(crate) diffs: Vec<String>,
    pub(crate) next: Option<String>,
}

struct Diagnosis {
    site: Site,
    plan: Plan,
    problems: Vec<Problem>,
}

struct Known {
    folder: Folder,
    outside: Vec<PathBuf>,
}

fn load_site(case: &Case<'_>) -> Result<Site> {
    let mut site = match case.folder {
        Some(folder) => Site::folder(folder, case.root, &case.web.static_audit)?,
        None => Site::urls(
            case.urls
                .iter()
                .map(|(url, source)| Page::parse(url, source.clone()))
                .collect(),
        ),
    };
    let pages: Vec<&Page> = site.pages.iter().map(|entry| &entry.page).collect();
    site.facts = Facts::gather(case.root, case.folder, &pages);
    Ok(site)
}

fn known(case: &Case<'_>, site: &Site) -> Known {
    let mut outside = case.others.clone();
    let Some(folder) = case.folder else {
        return Known {
            folder: Folder::Built,
            outside,
        };
    };
    outside.push(folder.to_path_buf());
    let texts = || {
        crate::engine::walk(&[case.root.to_path_buf()], false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !outside.iter().any(|dir| path.starts_with(dir)))
            .filter(|path| Dialect::detect(&path.to_string_lossy()).is_some())
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .collect()
    };
    let pages: Vec<&Page> = site.pages.iter().map(|entry| &entry.page).collect();
    Known {
        folder: classify(folder, case.root, &pages, texts),
        outside,
    }
}

fn page_of(case: &Case<'_>, site: &Site, result: &TargetResult) -> Option<usize> {
    let Some(folder) = case.folder else {
        return site
            .pages
            .iter()
            .position(|entry| entry.page.display == result.target);
    };
    let path = super::serve::resolve(folder, &result.target)?;
    site.pages
        .iter()
        .position(|entry| entry.path.as_deref() == Some(path.as_path()))
}

type Measured<'r> = BTreeMap<usize, Vec<&'r TargetResult>>;

fn measured<'r>(case: &Case<'_>, site: &Site, results: &'r [TargetResult]) -> Measured<'r> {
    let mut out: Measured<'r> = BTreeMap::new();
    for result in results {
        if let Some(page) = page_of(case, site, result) {
            out.entry(page).or_default().push(result);
        }
    }
    out
}

fn advise(site: &Site, seen: &Measured<'_>, allow_unsafe: bool) -> Advice {
    let mut advice = Advice::default();
    for (index, entry) in site.pages.iter().enumerate() {
        if redirects(&entry.page) {
            continue;
        }
        let mut doctor = Doctor::new(site, index, entry, false);
        doctor.examine();
        if allow_unsafe && let Some(results) = seen.get(&index) {
            doctor.measured = true;
            doctor.examine_measured(&Seen {
                url: results.first().map_or("", |result| result.url.as_str()),
                details: results.iter().map(|result| &result.detail).collect(),
            });
        }
        advice.steps.extend(doctor.advice.steps);
        advice.left.extend(doctor.advice.left);
    }
    advice
}

fn diagnose(
    case: &Case<'_>,
    known: &Known,
    site: Site,
    found: &[Found],
    results: &[TargetResult],
    undone: &BTreeSet<&'static str>,
) -> Diagnosis {
    let sources = if known.folder == Folder::Built {
        Sources::load(case.root, case.folder, &known.outside)
    } else {
        Sources::default()
    };
    let seen = measured(case, &site, results);
    let allow_unsafe = case.mode.allows_unsafe();
    let mut advice = advise(&site, &seen, allow_unsafe);
    advice.steps.retain(|step| !undone.contains(step.fix));
    let mut planner = Planner::new(&site, Ground::of(&known.folder, &sources), allow_unsafe);
    planner.measured_pages = seen.keys().copied().collect();
    let mut plan = planner.plan(advice);
    if case.mode != Mode::Look {
        planner.settle(&mut plan);
    }
    if allow_unsafe {
        let assets = Assets {
            site: &site,
            folder: &known.folder,
            root: case.root,
            outside: known.outside.clone(),
        };
        if !undone.contains("font-display") {
            assets.font_display(&mut plan);
        }
        if case.mode != Mode::Look && !undone.contains("image-size") {
            let details: Vec<(usize, Vec<&Detail>)> = seen
                .iter()
                .map(|(page, results)| (*page, results.iter().map(|one| &one.detail).collect()))
                .collect();
            assets.pictures(&details, &mut plan);
        }
    }
    plan.check();
    plan.leave_ignored(case.root);
    let problems = problems(&mut planner, &plan, found, &seen);
    Diagnosis {
        site,
        plan,
        problems,
    }
}

struct Notes<'p> {
    fixes: HashMap<(&'static str, usize, usize), Kind>,
    kept: HashMap<(&'static str, usize, Option<usize>), &'p Kept>,
}

impl<'p> Notes<'p> {
    fn of(plan: &'p Plan) -> Self {
        Self {
            fixes: plan
                .fixes
                .iter()
                .flat_map(|planned| {
                    planned
                        .covers
                        .iter()
                        .map(|(page, tag)| ((planned.fix.rule, *page, *tag), planned.fix.kind))
                })
                .collect(),
            kept: plan
                .kept
                .iter()
                .map(|kept| ((kept.fix, kept.page, kept.about), kept))
                .collect(),
        }
    }

    fn fill(&self, problem: &mut Problem, page: usize, tag: Option<usize>) {
        let Some(fix) = fix_for(&problem.rule) else {
            return;
        };
        if let Some(kind) = tag.and_then(|tag| self.fixes.get(&(fix, page, tag))) {
            problem.fix = Some(*kind);
        } else if let Some(kept) = self.kept.get(&(fix, page, tag)) {
            problem.reason = Some(kept.reason.clone());
        }
    }
}

struct Seat {
    page: usize,
    tag: Option<usize>,
    problem: Problem,
}

fn from_static(found: &Found) -> Problem {
    let diagnostic = &found.diagnostic;
    Problem {
        rule: diagnostic.rule.clone(),
        from: Judge::Static,
        severity: diagnostic.severity,
        page: diagnostic.path.clone(),
        form_factors: Vec::new(),
        selector: found.selector.clone(),
        snippet: found.snippet.clone(),
        file: None,
        line: None,
        candidates: Vec::new(),
        message: diagnostic.message.clone(),
        expected: rule_description(&diagnostic.rule)
            .unwrap_or_default()
            .to_owned(),
        fix: None,
        reason: None,
    }
}

fn from_lighthouse(site: &Site, page: usize, result: &TargetResult, seats: &mut Vec<Seat>) {
    let Some(entry) = site.pages.get(page) else {
        return;
    };
    for failure in &result.detail.failures {
        let rule = static_name(&failure.audit).to_owned();
        let mut spots: Vec<Option<&super::detail::Spot>> = failure.spots.iter().map(Some).collect();
        if spots.is_empty() {
            spots.push(None);
        }
        for spot in spots {
            let element = spot.and_then(|spot| {
                element_at(
                    &entry.page,
                    spot.path.as_deref()?,
                    spot.selector.as_deref().unwrap_or_default(),
                )
            });
            let tag = element
                .as_ref()
                .and_then(|element| Page::tag_index(element));
            let selector = spot.and_then(|spot| spot.selector.clone());
            let url = spot.and_then(|spot| spot.url.clone());
            let known = seats.iter_mut().find(|seat| {
                seat.page == page
                    && seat.problem.rule == rule
                    && (seat.tag.is_some() && seat.tag == tag
                        || (seat.problem.from == Judge::Lighthouse
                            && seat.problem.selector == selector
                            && url
                                .as_ref()
                                .is_none_or(|url| seat.problem.message.contains(url.as_str())))
                        || (seat.problem.from == Judge::Static && spot.is_none()))
            });
            if let Some(seat) = known {
                if !seat.problem.form_factors.contains(&result.form_factor) {
                    seat.problem.form_factors.push(result.form_factor);
                }
                continue;
            }
            let message = spot
                .and_then(|spot| spot.explanation.clone())
                .or_else(|| url.map(|url| format!("{}: {url}", failure.title)))
                .unwrap_or_else(|| failure.title.clone());
            seats.push(Seat {
                page,
                tag,
                problem: Problem {
                    rule: rule.clone(),
                    from: Judge::Lighthouse,
                    severity: Severity::Warn,
                    page: entry.page.display.clone(),
                    form_factors: vec![result.form_factor],
                    selector,
                    snippet: spot.and_then(|spot| spot.snippet.clone()),
                    file: None,
                    line: None,
                    candidates: Vec::new(),
                    message,
                    expected: failure.description.clone(),
                    fix: None,
                    reason: None,
                },
            });
        }
    }
}

fn problems(
    planner: &mut Planner<'_>,
    plan: &Plan,
    found: &[Found],
    seen: &Measured<'_>,
) -> Vec<Problem> {
    let site = planner.site;
    let index: HashMap<&str, usize> = site
        .pages
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.page.display.as_str(), index))
        .collect();
    let mut seats = Vec::new();
    let mut loose = Vec::new();
    for one in found {
        let problem = from_static(one);
        match index.get(one.diagnostic.path.as_str()) {
            Some(page) => seats.push(Seat {
                page: *page,
                tag: one.tag,
                problem,
            }),
            None => loose.push(Problem {
                file: Some(problem.page.clone()),
                line: Some(one.diagnostic.line),
                ..problem
            }),
        }
    }
    for (page, results) in seen {
        for result in results {
            from_lighthouse(site, *page, result, &mut seats);
        }
    }
    let notes = Notes::of(plan);
    let mut out: Vec<Problem> = seats
        .into_iter()
        .map(|seat| {
            let mut problem = seat.problem;
            notes.fill(&mut problem, seat.page, seat.tag);
            match seat.tag.map(|tag| planner.whereabouts(seat.page, tag)) {
                Some(Ok(Place { file, line })) => {
                    problem.file = Some(file);
                    problem.line = Some(line);
                }
                Some(Err(places)) => problem.candidates = places,
                None => {}
            }
            problem
        })
        .collect();
    out.extend(loose);
    out
}

fn originals(plan: &Plan) -> Files {
    plan.fixes
        .iter()
        .map(|planned| planned.work.path())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|path| Some((path.to_path_buf(), std::fs::read(path).ok()?)))
        .collect()
}

fn diffs(root: &Path, before: &Files, after: &Files) -> Vec<String> {
    before
        .iter()
        .filter_map(|(path, old)| {
            let new = after.get(path).filter(|new| *new != old)?;
            let name = super::display(path, root);
            Some(match (std::str::from_utf8(old), std::str::from_utf8(new)) {
                (Ok(old), Ok(new)) => crate::fmt::unified_diff(&name, old, new),
                _ => format!(
                    "Binary file {name}: {} to {}\n",
                    super::static_audit::human_bytes(old.len() as u64),
                    super::static_audit::human_bytes(new.len() as u64)
                ),
            })
        })
        .collect()
}

fn affected(
    case: &Case<'_>,
    site: &Site,
    plan: &Plan,
    results: &[TargetResult],
) -> Vec<TargetResult> {
    let changed: BTreeSet<&Path> = plan
        .fixes
        .iter()
        .map(|planned| planned.work.path())
        .collect();
    let shared = changed
        .iter()
        .any(|path| !super::static_audit::is_html(path));
    results
        .iter()
        .filter(|result| {
            shared
                || page_of(case, site, result)
                    .and_then(|page| site.pages.get(page)?.path.as_deref())
                    .is_some_and(|path| changed.contains(path))
        })
        .cloned()
        .collect()
}

fn audit_again(folder: &Path, root: &Path, config: &StaticConfig) -> Result<Vec<Found>> {
    if config.enabled {
        super::static_audit::audit_dir(folder, root, config)
    } else {
        Ok(Vec::new())
    }
}

fn record(fixes: &mut Vec<Fix>, plan: &Plan, undone: &BTreeSet<&str>, reason: Option<&String>) {
    for planned in &plan.fixes {
        let mut fix = planned.fix.clone();
        if undone.contains(fix.rule) {
            fix.state = State::Undone;
            fix.reason = reason.cloned();
        } else {
            fix.state = State::Applied;
        }
        fixes.push(fix);
    }
}

fn replace(results: &mut [TargetResult], newer: Vec<TargetResult>) {
    for new in newer {
        if let Some(result) = results.iter_mut().find(|one| one.key() == new.key()) {
            *result = new;
        }
    }
}

pub(crate) fn treat(mut case: Case<'_>) -> Result<Outcome> {
    let site = load_site(&case)?;
    let known = known(&case, &site);
    let mut found = std::mem::take(&mut case.found);
    let mut first = std::mem::take(&mut case.results);
    let mut results = first.clone();
    let mut undone = BTreeSet::new();
    let mut fixes = Vec::new();
    let mut now = diagnose(&case, &known, site, &found, &results, &undone);
    match case.mode {
        Mode::Look => {}
        Mode::Diff { .. } => {
            let before = originals(&now.plan);
            let after = now.plan.render(&before, &BTreeSet::new());
            fixes.extend(now.plan.fixes.iter().map(|planned| planned.fix.clone()));
            return Ok(Outcome {
                diffs: diffs(case.root, &before, &after),
                next: next_command(&case, &known, &now.plan),
                found,
                results,
                before: Vec::new(),
                fixes,
                problems: now.problems,
            });
        }
        Mode::Write { .. } if known.folder == Folder::Built => {
            let before = originals(&now.plan);
            write(&now.plan.render(&before, &BTreeSet::new()))?;
            record(&mut fixes, &now.plan, &undone, None);
            now.problems.retain(|problem| problem.fix.is_none());
            return Ok(Outcome {
                next: next_command(&case, &known, &now.plan),
                found,
                results,
                fixes,
                problems: now.problems,
                ..Outcome::default()
            });
        }
        Mode::Write { .. } => {
            for _ in 0..ROUNDS {
                let Some(folder) = case.folder.filter(|_| !now.plan.fixes.is_empty()) else {
                    break;
                };
                let trial = Trial {
                    originals: &originals(&now.plan),
                    before: affected(&case, &now.site, &now.plan, &results),
                    plan: &now.plan,
                    measure: case.measure,
                };
                let verdict = trial.run()?;
                if fixes.is_empty() {
                    replace(&mut first, verdict.before);
                }
                record(
                    &mut fixes,
                    &now.plan,
                    &verdict.undone,
                    verdict.reason.as_ref(),
                );
                undone.extend(verdict.undone);
                replace(&mut results, verdict.after);
                found = audit_again(folder, case.root, &case.web.static_audit)?;
                now = diagnose(&case, &known, load_site(&case)?, &found, &results, &undone);
            }
        }
    }
    let before = if fixes.is_empty() { Vec::new() } else { first };
    Ok(Outcome {
        found,
        results,
        before,
        fixes,
        problems: now.problems,
        ..Outcome::default()
    })
}

fn next_command(case: &Case<'_>, known: &Known, plan: &Plan) -> Option<String> {
    if known.folder != Folder::Built || plan.fixes.is_empty() {
        return None;
    }
    build_command(case.folder, case.root)
}
