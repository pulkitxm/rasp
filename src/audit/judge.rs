use std::collections::HashMap;
use std::path::Path;

use anyhow::{Result, bail};

use super::budget::{
    Aggregate, Baseline, Finding, Subject, TargetResult, aggregates, check_budgets,
    check_regressions, key_of,
};
use super::config::{Budgets, FormFactor, METRICS, Scope, WebConfig};
use super::lighthouse::PERFORMANCE;
use super::pages::{Page, PathGlobs};
use super::summary::{Report, changes};

fn site_path(page: &Page) -> Option<String> {
    let label = page
        .label
        .split_once("://")
        .map_or(page.label.as_str(), |(_, rest)| rest);
    (page.label != page.path).then(|| format!("/{label}"))
}

pub(crate) struct PageBudgets<'a> {
    base: &'a Budgets,
    patterns: Vec<(PathGlobs, &'a Budgets)>,
}

impl<'a> PageBudgets<'a> {
    pub(crate) fn new(web: &'a WebConfig) -> Result<Self> {
        let mut named: Vec<(&String, &Budgets)> = web.page_budgets.iter().collect();
        named.sort_by_key(|(pattern, _)| (pattern.len(), *pattern));
        Ok(Self {
            base: &web.budgets,
            patterns: named
                .into_iter()
                .map(|(pattern, budgets)| Ok((PathGlobs::new([pattern], "page-budgets")?, budgets)))
                .collect::<Result<_>>()?,
        })
    }

    pub(crate) fn of(&self, page: &Page) -> Budgets {
        let mut all = self
            .patterns
            .iter()
            .filter(|(globs, _)| {
                globs.matches(&page.path)
                    || site_path(page).is_some_and(|path| globs.matches(&path))
            })
            .fold(self.base.clone(), |all, (_, over)| all.overlaid(over));
        if let Some(own) = &page.budgets {
            all = all.overlaid(own);
        }
        all
    }
}

pub(crate) struct Judge<'a> {
    budgets: PageBudgets<'a>,
    planned: HashMap<&'a str, &'a Page>,
    pub(crate) web: &'a WebConfig,
    baseline: Option<&'a Baseline>,
}

impl<'a> Judge<'a> {
    pub(crate) fn new(
        planned: &'a [Page],
        web: &'a WebConfig,
        baseline: Option<&'a Baseline>,
    ) -> Result<Self> {
        Ok(Self {
            budgets: PageBudgets::new(web)?,
            planned: planned
                .iter()
                .map(|page| (page.label.as_str(), page))
                .collect(),
            web,
            baseline,
        })
    }

    pub(crate) fn findings(&self, target: &str, result: &TargetResult) -> Vec<Finding> {
        let subject = Subject {
            target,
            ..result.subject()
        };
        let mut found = self
            .planned
            .get(target)
            .map_or_default(|page| check_budgets(subject, &self.budgets.of(page)));
        let key = key_of(target, result.form_factor);
        if self.web.regression.levels.contains(&Scope::Page)
            && let Some(before) = self.baseline.and_then(|b| b.before(Scope::Page, &key))
        {
            found.extend(check_regressions(subject, before, &self.web.regression));
        }
        found
    }

    pub(crate) fn may_blame_load(&self, target: &str, result: &TargetResult, live: bool) -> bool {
        self.findings(target, result).iter().any(|finding| {
            may_come_from_load(finding)
                || (live
                    && finding.fails()
                    && ["best-practices", "seo"].contains(&finding.key.as_str()))
        })
    }

    pub(crate) fn whole_may_blame_load(&self, results: &[TargetResult]) -> Result<bool> {
        if !results.iter().any(|result| result.busy) {
            return Ok(false);
        }
        let levels = aggregates(results, self.web)?;
        let found = findings_of_levels(&levels, self.web, self.baseline);
        Ok(found.iter().any(may_come_from_load))
    }

    pub(crate) fn whole_depends_on_speed(&self) -> bool {
        let timed = |budgets: &Budgets| {
            [FormFactor::Mobile, FormFactor::Desktop].iter().any(|on| {
                let budgets = budgets.for_form_factor(*on);
                budgets.performance.is_some()
                    || METRICS.iter().any(|name| budgets.metric(name).is_some())
            })
        };
        let levels = &self.web.regression.levels;
        let compared = levels.contains(&Scope::Group) || levels.contains(&Scope::Site);
        timed(&self.web.site_budgets)
            || self.web.group_budgets.values().any(timed)
            || (compared && self.baseline.is_some())
    }
}

fn may_come_from_load(finding: &Finding) -> bool {
    let key = finding.key.as_str();
    finding.fails() && (key == PERFORMANCE || METRICS.contains(&key))
}

fn findings_of_levels(
    levels: &[Aggregate],
    web: &WebConfig,
    baseline: Option<&Baseline>,
) -> Vec<Finding> {
    let mut found = Vec::new();
    for level in levels {
        let budgets = match level.scope {
            Scope::Group => web.group_budgets.get(&level.target),
            _ => Some(&web.site_budgets),
        };
        if let Some(budgets) = budgets {
            found.extend(check_budgets(level.subject(), budgets));
        }
        if web.regression.levels.contains(&level.scope)
            && let Some(before) = baseline.and_then(|b| b.before(level.scope, &level.key()))
        {
            found.extend(check_regressions(level.subject(), before, &web.regression));
        }
    }
    found
}

pub(crate) fn whole(
    report: &mut Report,
    web: &WebConfig,
    baseline: Option<&Baseline>,
) -> Result<()> {
    report.medians = aggregates(&report.results, web)?;
    let found = findings_of_levels(&report.medians, web, baseline);
    report.findings.extend(found);
    report.changes = baseline.map(|baseline| changes(report, baseline));
    Ok(())
}

pub(crate) fn save_baseline(report: &Report, path: &Path) -> Result<()> {
    if !report.failed.is_empty() {
        bail!(
            "the baseline was not written, because {} could not be audited",
            crate::style::plural(report.failed.len(), "result")
        );
    }
    let busy = report.results.iter().filter(|result| result.busy).count();
    if busy > 0 {
        bail!(
            "the baseline was not written, because {} came from shards that audited many pages at once; run the shards with --jobs 1, or with at most half as many jobs as cores",
            crate::style::plural(busy, "result")
        );
    }
    Baseline::new(&report.results, &report.medians, report.problem_counts()).save(path)
}

#[cfg(test)]
mod tests {
    use super::PageBudgets;
    use crate::audit::config::WebConfig;
    use crate::audit::pages::Page;

    fn page(label: &str, path: &str) -> Page {
        Page {
            label: label.to_owned(),
            url: String::new(),
            path: path.to_owned(),
            group: String::new(),
            file: None,
            site: 0,
            name: None,
            form_factors: Vec::new(),
            budgets: None,
        }
    }

    #[test]
    fn a_page_budget_names_a_path_or_one_of_several_sites() {
        let matches = |glob: &str, page: &Page| {
            let toml = format!("[page-budgets.\"{glob}\"]\nperformance = 0.5\n");
            let web: WebConfig = toml::from_str(&toml).unwrap();
            PageBudgets::new(&web).unwrap().of(page) != web.budgets
        };
        let alone = page("/pricing", "/pricing");
        assert!(matches("/pricing", &alone));
        assert!(!matches("/*/pricing", &alone), "a locale before the path");
        assert!(!matches("/*/*", &alone));
        let live = page("https://a.test/docs/x", "/docs/x");
        assert!(matches("/a.test/**", &live));
        assert!(matches("/docs/**", &live));
        assert!(!matches("/b.test/**", &live));
        assert!(matches("/dist/docs/**", &page("dist/docs/x", "/docs/x")));
    }
}
