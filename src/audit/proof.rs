use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context as _, Result};

use super::budget::{TargetResult, format_score, metric_label};
use super::config::CATEGORIES;
use super::plan::Plan;
use super::remedies::{FIXES, Kind};

const SMALLEST_DROP: f64 = 0.03;
const CONFIRMING_RUNS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Loss {
    pub(crate) key: String,
    pub(crate) category: &'static str,
    pub(crate) before: f64,
    pub(crate) after: f64,
}

impl Loss {
    fn say(&self) -> String {
        format!(
            "{} on {} went from {} to {}",
            metric_label(self.category),
            self.key,
            format_score(self.before),
            format_score(self.after)
        )
    }
}

fn scores(result: &TargetResult, category: &str) -> Vec<f64> {
    result
        .each
        .iter()
        .filter_map(|run| run.scores.get(category).copied())
        .collect()
}

pub(crate) fn drops(before: &TargetResult, after: &TargetResult) -> Vec<Loss> {
    CATEGORIES
        .into_iter()
        .filter_map(|category| {
            let was = *before.median.scores.get(category)?;
            let is = *after.median.scores.get(category)?;
            let lowest = scores(before, category).into_iter().fold(was, f64::min);
            let highest = scores(before, category).into_iter().fold(was, f64::max);
            let room = if category == "performance" {
                SMALLEST_DROP.max(highest - lowest)
            } else {
                0.005
            };
            (was - is > room && is < lowest).then(|| Loss {
                key: before.key(),
                category,
                before: was,
                after: is,
            })
        })
        .collect()
}

pub(crate) type Measure<'a> = dyn Fn(&TargetResult, usize) -> Result<TargetResult> + 'a;
pub(crate) type Files = BTreeMap<PathBuf, Vec<u8>>;

pub(crate) fn write(files: &Files) -> Result<()> {
    for (path, bytes) in files {
        if std::fs::read(path).is_ok_and(|now| now == *bytes) {
            continue;
        }
        crate::write::replace(path, bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

pub(crate) struct Trial<'a> {
    pub(crate) plan: &'a Plan,
    pub(crate) originals: &'a Files,
    pub(crate) before: Vec<TargetResult>,
    pub(crate) measure: &'a Measure<'a>,
}

pub(crate) struct Verdict {
    pub(crate) undone: BTreeSet<&'static str>,
    pub(crate) reason: Option<String>,
    pub(crate) after: Vec<TargetResult>,
    pub(crate) before: Vec<TargetResult>,
}

fn pooled(one: &TargetResult, more: TargetResult) -> TargetResult {
    let mut each = one.each.clone();
    each.extend(more.each);
    TargetResult {
        runs: each.len(),
        median: super::lighthouse::median(&each),
        each,
        ..one.clone()
    }
}

impl Trial<'_> {
    fn state(&self, without: &BTreeSet<&'static str>) -> Files {
        self.plan.render(self.originals, without)
    }

    fn measure_all(
        &self,
        pages: &[TargetResult],
        runs: Option<usize>,
    ) -> Result<Vec<TargetResult>> {
        pages
            .iter()
            .map(|page| (self.measure)(page, runs.unwrap_or(page.runs)))
            .collect()
    }

    fn compare(before: &[TargetResult], after: &[TargetResult]) -> Vec<Loss> {
        before
            .iter()
            .zip(after)
            .flat_map(|(before, after)| drops(before, after))
            .collect()
    }

    pub(crate) fn run(&self) -> Result<Verdict> {
        let verdict = self.judge();
        if verdict.is_err() {
            write(self.originals)?;
        }
        verdict.context("rasp put the files back, because it could not write or measure the fixes")
    }

    fn judge(&self) -> Result<Verdict> {
        let nothing = BTreeSet::new();
        write(&self.state(&nothing))?;
        let after = self.measure_all(&self.before, None)?;
        let suspects: BTreeSet<String> = Self::compare(&self.before, &after)
            .into_iter()
            .map(|drop| drop.key)
            .collect();
        if suspects.is_empty() {
            return Ok(Verdict {
                undone: nothing,
                reason: None,
                after,
                before: Vec::new(),
            });
        }
        let pick = |all: &[TargetResult]| -> Vec<TargetResult> {
            all.iter()
                .filter(|result| suspects.contains(&result.key()))
                .cloned()
                .collect()
        };
        let runs = Some(CONFIRMING_RUNS);
        let again = pick(&after);
        let again: Vec<TargetResult> = again
            .iter()
            .zip(self.measure_all(&again, runs)?)
            .map(|(one, more)| pooled(one, more))
            .collect();
        write(self.originals)?;
        let base = pick(&self.before);
        let base: Vec<TargetResult> = base
            .iter()
            .zip(self.measure_all(&base, runs)?)
            .map(|(one, more)| pooled(one, more))
            .collect();
        let found = Self::compare(&base, &again);
        let Some(worst) = found.first() else {
            write(&self.state(&nothing))?;
            return Ok(Verdict {
                undone: nothing,
                reason: None,
                after: after
                    .into_iter()
                    .map(|result| {
                        again
                            .iter()
                            .find(|one| one.key() == result.key())
                            .cloned()
                            .unwrap_or(result)
                    })
                    .collect(),
                before: base,
            });
        };
        let reason = worst.say();
        let undone = self.culprit(&base)?;
        write(&self.state(&undone))?;
        let after = self.measure_all(&self.before, None)?;
        Ok(Verdict {
            undone,
            reason: Some(reason),
            after,
            before: base,
        })
    }

    fn culprit(&self, base: &[TargetResult]) -> Result<BTreeSet<&'static str>> {
        let used: BTreeSet<&'static str> = self
            .plan
            .fixes
            .iter()
            .map(|planned| planned.fix.rule)
            .collect();
        let mut order: Vec<&'static str> = FIXES
            .iter()
            .filter(|(id, _, _)| used.contains(id))
            .map(|(id, _, _)| *id)
            .collect();
        order.sort_by_key(|id| {
            FIXES
                .iter()
                .find(|(other, _, _)| other == id)
                .is_some_and(|(_, kind, _)| *kind == Kind::Safe)
        });
        if order.len() > 1 {
            for rule in order {
                let without = BTreeSet::from([rule]);
                write(&self.state(&without))?;
                let now = self.measure_all(base, Some(CONFIRMING_RUNS))?;
                if Self::compare(base, &now).is_empty() {
                    return Ok(without);
                }
            }
        }
        Ok(used)
    }
}

#[cfg(test)]
mod tests {
    use super::drops;
    use crate::audit::budget::TargetResult;
    use crate::audit::config::FormFactor;
    use crate::audit::detail::Detail;
    use crate::audit::lighthouse::{Measurement, median};

    fn result(category: &str, scores: &[f64]) -> TargetResult {
        let each: Vec<Measurement> = scores
            .iter()
            .map(|score| {
                let mut run = Measurement::default();
                _ = run.scores.insert(category.to_owned(), *score);
                run
            })
            .collect();
        TargetResult {
            target: "/".to_owned(),
            url: "/".to_owned(),
            form_factor: FormFactor::Mobile,
            runs: each.len(),
            median: median(&each),
            warnings: Vec::new(),
            each,
            detail: Detail::default(),
            owner: 0,
        }
    }

    #[test]
    fn a_drop_counts_only_beyond_the_noise() {
        let speed = |before: &[f64], after: &[f64]| {
            drops(
                &result("performance", before),
                &result("performance", after),
            )
            .len()
        };
        assert_eq!(speed(&[0.80, 0.82, 0.90], &[0.78, 0.79, 0.80]), 0, "noisy");
        assert_eq!(speed(&[0.90, 0.90, 0.91], &[0.88, 0.88, 0.89]), 0, "small");
        assert_eq!(speed(&[0.90, 0.90, 0.91], &[0.80, 0.82, 0.83]), 1, "real");
        assert_eq!(speed(&[0.80], &[0.95]), 0, "better");
        assert_eq!(
            drops(&result("seo", &[1.0]), &result("seo", &[0.92])).len(),
            1,
            "a category without noise"
        );
    }
}
