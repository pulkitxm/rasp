use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use super::Case;
use super::plan::{Fix, Kept, NEEDS_UNSAFE, Plan};
use super::remedies::{FIXES, Kind};
use crate::audit::budget::TargetResult;
use crate::audit::config::CATEGORIES;
use crate::audit::problem::Source;
use crate::audit::static_audit::rule_description;
use crate::audit::summary::{Change, Report, Shared};
use crate::diagnostic::Diagnostic;

const MOST_PLACES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    Planned,
    Fixed,
    Undone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Repair {
    pub(crate) rule: String,
    pub(crate) state: State,
    pub(crate) safe: bool,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) message: String,
    pub(crate) pages: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Left {
    pub(crate) rule: String,
    pub(crate) reason: String,
    pub(crate) findings: usize,
    pub(crate) pages: Vec<String>,
    #[serde(default)]
    pub(crate) more_pages: usize,
    pub(crate) places: Vec<Source>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) todo: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Treatment {
    pub(crate) dry_run: bool,
    pub(crate) repairs: Vec<Repair>,
    pub(crate) left: Vec<Left>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) scores: Vec<Change>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) diff: String,
}

pub(crate) fn fixes(count: usize) -> String {
    if count == 1 {
        "1 fix".to_owned()
    } else {
        format!("{count} fixes")
    }
}

impl Treatment {
    pub(crate) fn count(&self, state: State) -> usize {
        self.repairs
            .iter()
            .filter(|repair| repair.state == state)
            .count()
    }
}

pub(crate) fn repair(fix: &Fix, state: State, reason: Option<String>) -> Repair {
    Repair {
        rule: fix.rule.to_owned(),
        state,
        safe: fix.kind == Kind::Safe,
        file: fix.file.clone(),
        line: fix.line,
        message: fix.message.clone(),
        pages: fix.pages,
        reason,
    }
}

pub(crate) fn left(plan: &Plan, name: &dyn Fn(usize) -> Option<String>) -> Vec<Left> {
    let mut grouped: BTreeMap<(&str, &str), Vec<&Kept>> = BTreeMap::new();
    for kept in &plan.kept {
        grouped
            .entry((kept.fix, &kept.reason))
            .or_default()
            .push(kept);
    }
    grouped
        .into_iter()
        .map(|((rule, reason), all)| {
            let mut pages: Vec<String> = all
                .iter()
                .filter_map(|kept| kept.page.and_then(name))
                .collect();
            pages.sort();
            pages.dedup();
            let mut places: Vec<Source> = all
                .iter()
                .flat_map(|kept| &kept.places)
                .map(|place| Source {
                    file: place.file.clone(),
                    line: place.line,
                })
                .collect();
            places.sort();
            places.dedup();
            places.truncate(MOST_PLACES);
            let more_pages = pages.len().saturating_sub(MOST_PLACES);
            pages.truncate(MOST_PLACES);
            Left {
                rule: rule.to_owned(),
                reason: reason.to_owned(),
                findings: all.len(),
                pages,
                more_pages,
                places,
                todo: if reason.starts_with(NEEDS_UNSAFE) {
                    String::new()
                } else {
                    todo(rule)
                },
            }
        })
        .collect()
}

pub(crate) type Known = HashMap<(&'static str, String), usize>;

const UNCERTAIN: &str = "rasp is not certain of a fix";
const UNFIXABLE: &str = "rasp has no fix for it";
const FOREIGN: &str = "the page is not UTF-8, and rasp only fixes pages that are";

fn has_fix(rule: &str) -> bool {
    FIXES.iter().any(|(fix, _)| *fix == rule)
}

fn unexplained(rule: &str, reason: &str, mut pages: Vec<String>) -> Left {
    let findings = pages.len();
    pages.sort();
    pages.dedup();
    let more_pages = pages.len().saturating_sub(MOST_PLACES);
    pages.truncate(MOST_PLACES);
    Left {
        rule: rule.to_owned(),
        reason: reason.to_owned(),
        findings,
        pages,
        more_pages,
        places: Vec::new(),
        todo: todo(rule),
    }
}

fn todo(rule: &str) -> String {
    rule_description(rule).unwrap_or_default().to_owned()
}

fn places(problem: &Shared) -> Vec<Source> {
    let mut places: Vec<Source> = problem
        .causes
        .iter()
        .filter_map(|cause| cause.source.clone().or_else(|| cause.place.built.clone()))
        .collect();
    places.sort();
    places.dedup();
    places.truncate(MOST_PLACES);
    places
}

pub(crate) fn without_fix(
    found: &[Diagnostic],
    known: &Known,
    foreign: &BTreeSet<&str>,
    case: &Case<'_>,
) -> Vec<Left> {
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for one in found {
        *counts.entry((&one.rule, &one.path)).or_default() += 1;
    }
    let mut grouped: BTreeMap<(&str, &str), Vec<String>> = BTreeMap::new();
    for ((rule, page), count) in counts {
        if case.only.as_ref().is_some_and(|only| !only.contains(page)) {
            continue;
        }
        let explained = FIXES
            .iter()
            .find(|(fix, _)| *fix == rule)
            .and_then(|(fix, _)| known.get(&(*fix, page.to_owned())))
            .copied()
            .unwrap_or_default();
        let name = case.names.get(page).map_or(page, String::as_str);
        let reason = if !has_fix(rule) {
            UNFIXABLE
        } else if foreign.contains(page) {
            FOREIGN
        } else {
            UNCERTAIN
        };
        grouped
            .entry((rule, reason))
            .or_default()
            .extend(std::iter::repeat_n(
                name.to_owned(),
                count.saturating_sub(explained),
            ));
    }
    grouped
        .into_iter()
        .filter(|(_, pages)| !pages.is_empty())
        .map(|((rule, reason), pages)| unexplained(rule, reason, pages))
        .collect()
}

const SEEN_BY_LIGHTHOUSE: [(&str, &str); 15] = [
    ("aria-roles", "aria-role"),
    ("aria-valid-attr", "aria-attribute"),
    ("charset", "charset"),
    ("doctype", "doctype"),
    ("document-title", "document-title"),
    ("font-display-insight", "font-display"),
    ("html-has-lang", "html-lang"),
    ("image-alt", "image-alt"),
    ("meta-description", "meta-description"),
    ("meta-viewport", "viewport-zoom"),
    ("network-dependency-tree-insight", "preconnect"),
    ("render-blocking-insight", "render-blocking-script"),
    ("unminified-css", "minify"),
    ("unminified-javascript", "minify"),
    ("unsized-images", "image-dimensions"),
];

#[derive(Debug, Default)]
pub(crate) struct Told {
    pages: BTreeSet<(String, String)>,
    everywhere: BTreeSet<String>,
    planned: BTreeSet<String>,
}

impl Told {
    pub(crate) fn page(&mut self, rule: &str, page: &str) {
        _ = self.pages.insert((rule.to_owned(), page.to_owned()));
    }

    pub(crate) fn everywhere(&mut self, rule: &str) {
        _ = self.everywhere.insert(rule.to_owned());
    }

    pub(crate) fn planned(&mut self, rule: &str) {
        _ = self.planned.insert(rule.to_owned());
    }

    fn about(&self, rule: &str, page: &str) -> bool {
        self.everywhere.contains(rule) || self.pages.contains(&(rule.to_owned(), page.to_owned()))
    }
}

pub(crate) fn still_there(report: &Report, told: &Told) -> Vec<Left> {
    report
        .problems
        .iter()
        .filter_map(|problem| {
            let own = SEEN_BY_LIGHTHOUSE
                .iter()
                .find(|(audit, _)| *audit == problem.audit)
                .map_or(problem.audit.as_str(), |(_, rule)| rule);
            let pages: Vec<String> = problem
                .pages
                .iter()
                .filter(|page| !told.about(own, page) && !told.about(&problem.audit, page))
                .cloned()
                .collect();
            let reason = if told.planned.contains(own) {
                "rasp only knows after the build whether the planned fixes help here"
            } else if has_fix(own) {
                UNCERTAIN
            } else {
                UNFIXABLE
            };
            (!pages.is_empty()).then(|| Left {
                places: places(problem),
                todo: problem.fix.clone(),
                ..unexplained(&problem.audit, reason, pages)
            })
        })
        .collect()
}

type Measured<'a> = HashMap<(&'a str, &'static str), &'a TargetResult>;

pub(crate) fn by_page(results: &[TargetResult]) -> Measured<'_> {
    results
        .iter()
        .map(|result| ((result.target.as_str(), result.form_factor.name()), result))
        .collect()
}

pub(crate) fn scores(before: &[TargetResult], after: &[TargetResult]) -> Vec<Change> {
    let mut changes = Vec::new();
    let known = by_page(before);
    for now in after {
        let Some(was) = known.get(&(now.target.as_str(), now.form_factor.name())) else {
            continue;
        };
        for category in CATEGORIES {
            let (Some(before), Some(now_score)) = (
                was.median.scores.get(category),
                now.median.scores.get(category),
            ) else {
                continue;
            };
            if (before - now_score).abs() >= 0.005 {
                changes.push(Change {
                    target: now.target.clone(),
                    form_factor: now.form_factor,
                    key: category.to_owned(),
                    before: *before,
                    now: *now_score,
                });
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::{Told, UNCERTAIN, UNFIXABLE, still_there};
    use crate::audit::problem::Source;
    use crate::audit::summary::{Cause, Report, Shared};

    #[test]
    fn a_problem_is_listed_for_every_page_that_was_not_told() {
        let source = Source {
            file: "src/a.astro".to_owned(),
            line: 3,
        };
        let problem = |audit: &str, pages: &[&str]| Shared {
            audit: audit.to_owned(),
            fix: format!("Repair {audit}."),
            causes: vec![Cause {
                source: Some(source.clone()),
                ..Cause::default()
            }],
            pages: pages.iter().map(|page| (*page).to_owned()).collect(),
            ..Shared::default()
        };
        let report = Report {
            problems: vec![
                problem("font-display-insight", &["/", "/b.html"]),
                problem("unminified-css", &["/"]),
                problem("color-contrast", &["/"]),
                problem("aria-roles", &["/", "/b.html"]),
                problem("aria-valid-attr", &["/"]),
            ],
            ..Report::default()
        };
        let mut told = Told::default();
        told.page("font-display", "/");
        told.everywhere("minify");
        told.page("aria-role", "/");
        told.page("aria-attribute", "/");
        let left = still_there(&report, &told);
        let shown: Vec<_> = left
            .iter()
            .map(|left| {
                (
                    left.rule.as_str(),
                    left.reason.as_str(),
                    left.pages.join(" "),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("font-display-insight", UNCERTAIN, "/b.html".to_owned()),
                ("color-contrast", UNFIXABLE, "/".to_owned()),
                ("aria-roles", UNCERTAIN, "/b.html".to_owned()),
            ]
        );
        assert_eq!(left[1].todo, "Repair color-contrast.");
        assert_eq!(left[1].places, [source]);
    }
}
