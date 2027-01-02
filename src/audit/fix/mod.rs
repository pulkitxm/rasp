mod aria;
mod assets;
#[cfg(feature = "js")]
mod bundle;
mod bundled;
mod counted;
mod edit;
mod image_size;
mod journal;
#[cfg(feature = "js")]
mod jsx;
mod languages;
mod length;
mod makers;
mod minify;
mod names;
mod origin;
pub(crate) mod outcome;
pub(super) mod page;
mod pictures;
mod plan;
mod programs;
mod remedies;
mod runtime;
mod scripts;
pub(crate) mod show;
mod site;
mod sources;
mod styles;
mod tags;
mod template;
mod trial;
mod webp;
mod words;
mod written;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use anyhow::{Result, bail};
use clap::Args;

use self::assets::Assets;
use self::journal::Journal;
use self::origin::{Nature, build_command};
use self::outcome::{
    Known, State, Told, Treatment, fixes, left, repair, scores, still_there, without_fix,
};
use self::pictures::Pictures;
use self::plan::{Cure, Plan, Planner, TOGETHER};
use self::remedies::{Advice, Doctor};
use self::site::{Home, Kinds, Site};
use self::sources::Sources;
use self::trial::Trial;
use super::budget::TargetResult;
use super::config::WebConfig;
use super::discover::Folder;
use super::lighthouse::Origin;
use super::run::progress;
use super::summary::Report;
use crate::diagnostic::Severity;

#[derive(Debug, Args, Clone, Default)]
pub(crate) struct FixArgs {
    #[arg(
        long,
        conflicts_with_all = ["shard", "no_static"],
        help = "Fix what the audit finds in the files the pages are built from, build and audit again, and undo a fix that does not help"
    )]
    pub(crate) fix: bool,
    #[arg(
        long,
        requires = "fix",
        conflicts_with_all = ["update_baseline", "post"],
        help = "Show the diff of every fix, change no file of the site and run no build"
    )]
    pub(crate) dry_run: bool,
    #[arg(
        long = "unsafe",
        requires = "fix",
        help = "Also apply fixes that can change how a page behaves"
    )]
    pub(crate) allow_unsafe: bool,
    #[arg(
        long,
        requires = "fix",
        value_name = "COMMAND",
        help = "Command that builds the site, run before and after the fixes (default build under [audit.web])"
    )]
    pub(crate) build: Option<String>,
}

pub(crate) type Again<'a> = dyn Fn(Option<(&BTreeSet<String>, &Report)>) -> Result<Report> + 'a;

pub(crate) struct Case<'a> {
    pub(crate) root: &'a Path,
    pub(crate) folders: &'a [Folder],
    pub(crate) web: &'a WebConfig,
    pub(crate) names: &'a BTreeMap<String, String>,
    pub(crate) only: Option<BTreeSet<String>>,
    pub(crate) vendored: bool,
    pub(crate) dry_run: bool,
    pub(crate) allow_unsafe: bool,
    pub(crate) build: Option<&'a str>,
    pub(crate) journal: Option<&'a Journal>,
    pub(crate) again: &'a Again<'a>,
}

pub(crate) use self::remedies::FIXES;
pub(crate) use self::trial::build;

#[derive(Debug, Default)]
pub(crate) struct Prepared {
    pub(crate) build: Option<String>,
    pub(crate) journal: Option<Journal>,
    pub(crate) notes: Vec<String>,
}

pub(crate) fn prepare(args: &FixArgs, web: &WebConfig, root: &Path) -> Result<Prepared> {
    if !args.fix {
        return Ok(Prepared::default());
    }
    if !web.static_audit.enabled {
        bail!("--fix checks its fixes with the static audit, which [audit.web.static] turns off");
    }
    let build_with = args.build.clone().or_else(|| web.build.clone());
    if args.dry_run {
        let notes = if journal::unfinished(root) {
            vec!["an earlier --fix was stopped before it checked its fixes; the next --fix puts them back".to_owned()]
        } else {
            Vec::new()
        };
        return Ok(Prepared {
            build: build_with,
            journal: None,
            notes,
        });
    }
    let journal = Journal::open(root)?;
    let notes = journal.recover()?;
    journal.guard();
    for note in &notes {
        progress(&format!("rasp: {note}"));
    }
    Ok(Prepared {
        build: build_with,
        journal: Some(journal),
        notes,
    })
}

impl Prepared {
    pub(crate) fn build_first(&self, root: &Path) -> Result<()> {
        match (&self.journal, &self.build) {
            (Some(journal), Some(command)) => build(command, root, Some(journal)),
            _ => Ok(()),
        }
    }
}

pub(crate) fn refuse_without_build(folders: &[Folder], root: &Path, web: &WebConfig) -> Result<()> {
    let site = Site::load(
        folders,
        root,
        &web.static_audit,
        Kinds::Guess {
            has_build: false,
            built: web.built,
        },
    )?;
    let Some(home) = built(&site) else {
        return Ok(());
    };
    let folder = &home.folder;
    let hint = build_command(&folder.dir, root).map_or_else(
        || "with the command that builds it".to_owned(),
        |hint| format!("\"{}\"", hint.replace('"', "\\\"")),
    );
    bail!(
        "{} looks like a built folder ({}), so rasp has to build it again to check its fixes; pass --build {hint}, or set build under [audit.web] in rasp.toml, or use --dry-run to see the fixes it would make; if its pages are written by hand, set built = false there",
        super::discover::relative(&folder.dir, root),
        home.why
    );
}

pub(crate) fn origins(
    case: &Case<'_>,
    site: &Site,
    report: &Report,
) -> BTreeMap<usize, Vec<Origin>> {
    let mut found: BTreeMap<usize, Vec<Origin>> = BTreeMap::new();
    let mut results: HashMap<&str, Vec<&TargetResult>> = HashMap::new();
    for result in &report.results {
        results.entry(&result.target).or_default().push(result);
    }
    for (index, entry) in site.pages.iter().enumerate() {
        let Some(name) = case.names.get(&entry.page.display) else {
            continue;
        };
        for result in results.get(name.as_str()).into_iter().flatten() {
            let all = found.entry(index).or_default();
            for origin in &result.hints.preconnect {
                if !all.contains(origin) {
                    all.push(origin.clone());
                }
            }
        }
    }
    found
}

pub(crate) fn advise(
    site: &Site,
    case: &Case<'_>,
    origins: &BTreeMap<usize, Vec<Origin>>,
) -> Advice {
    let rules = &case.web.static_audit.rules;
    let off = |rule: &str| rules.get(rule) == Some(&Severity::Off);
    let mut advice = Advice::default();
    for (index, entry) in site.pages.iter().enumerate() {
        if !entry.examined {
            continue;
        }
        let origins = origins.get(&index).map_or(&[][..], Vec::as_slice);
        let mut doctor = Doctor::new(site, index, entry, origins);
        doctor.examine();
        advice.steps.extend(doctor.advice.steps);
        advice.left.extend(doctor.advice.left);
    }
    advice.steps.retain(|step| !off(step.fix));
    advice.left.retain(|left| !off(left.fix));
    advice
}

fn diagnose(case: &Case<'_>, site: &Site, sources: &Sources, report: &Report) -> Plan {
    let origins = origins(case, site, report);
    let rules = &case.web.static_audit.rules;
    let off = |rule: &str| rules.get(rule) == Some(&Severity::Off);
    let mut planner = Planner::new(site, sources, case.allow_unsafe);
    planner.measured_pages = origins.keys().copied().collect();
    let mut plan = planner.plan(advise(site, case, &origins));
    planner.settle(&mut plan);
    if !off("font-display") {
        let sheets = case.only.as_ref().map(|only| site.sheets_of(only));
        let assets = Assets {
            site,
            root: case.root,
            only: sheets.as_ref(),
        };
        assets.font_display(&mut plan);
    }
    if !off("minify")
        && report
            .results
            .iter()
            .any(|result| !result.hints.unminified.is_empty())
    {
        minify::turn_on(
            site,
            case.root,
            (case.only.is_some(), case.allow_unsafe),
            &mut plan,
        );
    }
    if !off(pictures::RULE) {
        let pages = case.only.as_ref();
        let sheets = pages.map(|only| site.sheets_of(only));
        let pictures = Pictures {
            site,
            sources,
            root: case.root,
            only: pages.zip(sheets.as_ref()),
            allow_unsafe: case.allow_unsafe,
        };
        pictures.lighten(report, &mut plan);
    }
    plan.check();
    plan.leave_unwritable(case.root, case.dry_run);
    plan.keep_groups_whole(TOGETHER);
    if let Some(only) = &case.only {
        plan.only_on(&|page| {
            site.pages
                .get(page)
                .is_some_and(|entry| only.contains(&entry.page.display))
        });
    }
    plan
}

fn known(plan: &Plan, site: &Site) -> Known {
    let planned = plan.fixes.iter().flat_map(|planned| {
        planned
            .covers
            .iter()
            .map(|(page, _)| (planned.fix.rule, *page))
    });
    let kept = plan
        .kept
        .iter()
        .filter_map(|kept| Some((kept.fix, kept.page?)));
    let mut known = Known::new();
    for (rule, page) in planned.chain(kept) {
        if let Some(entry) = site.pages.get(page) {
            *known.entry((rule, entry.page.display.clone())).or_default() += 1;
        }
    }
    let shown = plan
        .fixes
        .iter()
        .filter_map(|planned| Some(&planned.swap.as_ref()?.shown));
    let left = plan
        .kept
        .iter()
        .filter(|kept| kept.fix == pictures::RULE)
        .filter_map(|kept| Some(&kept.places.first()?.file));
    for path in shown.chain(left) {
        *known.entry((pictures::RULE, path.clone())).or_default() += 1;
    }
    known
}

fn told(
    plan: &Plan,
    first: &Report,
    undone: Option<&BTreeSet<usize>>,
    name: &dyn Fn(usize) -> Option<String>,
    names: &BTreeMap<String, String>,
) -> Told {
    let mut told = Told::default();
    let mut gone: BTreeSet<(&str, String)> = BTreeSet::new();
    for (at, planned) in plan.fixes.iter().enumerate() {
        let rule = planned.fix.rule;
        let pages = planned.covers.iter().filter_map(|(page, _)| name(*page));
        if undone.is_some_and(|undone| !undone.contains(&at)) {
            gone.extend(pages.map(|page| (rule, page)));
            continue;
        }
        for page in pages {
            told.page(rule, &page);
        }
        match planned.cure {
            Cure::Config => told.everywhere(rule),
            Cure::Font(_) if undone.is_none() => told.planned(rule),
            Cure::Font(_) | Cure::Pages(_) | Cure::Picture => {}
        }
    }
    for found in &first.static_findings {
        let page = names
            .get(found.path.as_str())
            .map_or(found.path.as_str(), |name| name);
        if !gone.contains(&(found.rule.as_str(), page.to_owned())) {
            told.page(&found.rule, page);
        }
    }
    for kept in &plan.kept {
        match kept.page.and_then(name) {
            Some(page) => told.page(kept.fix, &page),
            None if kept.fix == "minify" => told.everywhere(kept.fix),
            None => {}
        }
    }
    told
}

fn built(site: &Site) -> Option<&Home> {
    site.homes.iter().find(|home| home.nature == Nature::Built)
}

pub(crate) fn treat(case: &Case<'_>, mut report: Report) -> Result<Report> {
    let mut site = Site::load(
        case.folders,
        case.root,
        &case.web.static_audit,
        Kinds::Guess {
            has_build: case.build.is_some(),
            built: case.web.built,
        },
    )?;
    site.vendored = case.vendored;
    let folders: Vec<&Path> = site
        .homes
        .iter()
        .filter(|home| !matches!(home.nature, Nature::Itself(_)))
        .map(|home| home.folder.dir.as_path())
        .collect();
    let sources = if built(&site).is_some() {
        Sources::load(case.root, &folders)
    } else {
        Sources::default()
    };
    let plan = diagnose(case, &site, &sources, &report);
    let name = |page: usize| {
        let shown = &site.pages.get(page)?.page.display;
        Some(case.names.get(shown).unwrap_or(shown).clone())
    };
    let foreign: BTreeSet<&str> = site
        .pages
        .iter()
        .filter(|entry| entry.foreign)
        .map(|entry| entry.page.display.as_str())
        .collect();
    let mut left = left(&plan, &name);
    left.extend(without_fix(
        &report.static_findings,
        &known(&plan, &site),
        &foreign,
        case,
    ));
    if case.dry_run || plan.fixes.is_empty() {
        let all: BTreeSet<usize> = (0..plan.fixes.len()).collect();
        let before = plan.render(&BTreeSet::new());
        let diff: String = plan
            .render(&all)
            .iter()
            .filter_map(|(path, after)| {
                let before = before.get(path).filter(|before| *before != after)?;
                let shown = super::discover::relative(path, case.root);
                Some(crate::fmt::unified_diff(&shown, before, after))
            })
            .collect();
        let mut treatment = Treatment {
            dry_run: case.dry_run,
            repairs: plan
                .fixes
                .iter()
                .map(|planned| repair(&planned.fix, State::Planned, None))
                .collect(),
            left,
            scores: Vec::new(),
            diff,
        };
        treatment.left.extend(still_there(
            &report,
            &told(&plan, &report, None, &name, case.names),
        ));
        report.fixes = Some(treatment);
        return Ok(report);
    }
    progress(&format!("rasp audit: applying {}", fixes(plan.fixes.len())));
    let verdict = Trial::new(case, &plan, &report, &site).run()?;
    let mut now = verdict.report;
    let undone: BTreeSet<usize> = verdict.undone.keys().copied().collect();
    let mut treatment = Treatment {
        dry_run: false,
        repairs: plan
            .fixes
            .iter()
            .enumerate()
            .map(|(at, planned)| {
                verdict.undone.get(&at).map_or_else(
                    || repair(&planned.fix, State::Fixed, None),
                    |reason| repair(&planned.fix, State::Undone, Some(reason.clone())),
                )
            })
            .collect(),
        left,
        scores: scores(&report.results, &now.results),
        diff: String::new(),
    };
    treatment.left.extend(still_there(
        &now,
        &told(&plan, &report, Some(&undone), &name, case.names),
    ));
    now.fixes = Some(treatment);
    Ok(now)
}
