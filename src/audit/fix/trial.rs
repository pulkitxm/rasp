use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

use super::assets::Assets;
use super::journal::{Journal, create, mode_of, put_back, read_file};
use super::outcome::{by_page, fixes};
use super::pictures::{self, Swap, showing};
use super::plan::{Cure, Files, Plan, Planned, TOGETHER};
use super::site::{Kinds, Site};
use super::{Case, advise, origins};
use crate::audit::budget::{TargetResult, format_score, metric_label};
use crate::audit::config::CATEGORIES;
use crate::audit::run::progress;
use crate::audit::summary::{Failure, Report};
use crate::style::plural;

const NOISE: f64 = 3.0;
const ROUNDING: f64 = 0.5;
const SAID: usize = 12;
const EARLY: usize = 4;
const STILL: &str = "the finding is still there after the fix";
const REWRITTEN: &str = "the build writes this file, so the fix belongs in its source";

const ONCE_A_PAGE: [(&str, &str); 6] = [
    ("charset", "charset"),
    ("doctype", "doctype"),
    ("document-title", "document-title"),
    ("html-lang", "html-has-lang"),
    ("meta-description", "meta-description"),
    ("meta-viewport", "meta-viewport"),
];

type Counts = BTreeMap<(String, String), usize>;
type Marked = BTreeMap<(String, String, String), usize>;

fn mark(site: &Site, rule: &str, page: usize, about: usize) -> Option<(String, String, String)> {
    let entry = site.pages.get(page)?;
    let tag = entry.page.tags.get(about)?;
    let named = ["id", "href", "src"]
        .iter()
        .filter_map(|name| tag.attr(name)?.value.text())
        .collect::<Vec<_>>()
        .join(" ");
    Some((
        rule.to_owned(),
        entry.page.display.clone(),
        format!("{} {named}", tag.name),
    ))
}

#[derive(Debug, Default)]
pub(crate) struct Signs {
    pages: BTreeSet<String>,
    open: Counts,
    marked: Marked,
    families: BTreeMap<String, usize>,
}

impl Signs {
    pub(crate) fn of(site: &Site, case: &Case<'_>, report: &Report) -> Self {
        let advice = advise(site, case, &origins(case, site, report));
        let mut open = Counts::new();
        let mut marked = Marked::new();
        let marks = advice
            .steps
            .iter()
            .map(|step| (step.fix, step.page, step.about))
            .chain(
                advice
                    .left
                    .iter()
                    .map(|left| (left.fix, left.page, left.about)),
            )
            .filter_map(|(rule, page, about)| mark(site, rule, page, about?));
        for key in marks {
            *marked.entry(key).or_default() += 1;
        }
        let about = advice
            .steps
            .iter()
            .map(|step| (step.fix, step.page))
            .chain(advice.left.iter().map(|left| (left.fix, left.page)));
        for (rule, page) in about {
            if let Some(entry) = site.pages.get(page) {
                *open
                    .entry((rule.to_owned(), entry.page.display.clone()))
                    .or_default() += 1;
            }
        }
        let sheets = case.only.as_ref().map(|only| site.sheets_of(only));
        let assets = Assets {
            site,
            root: case.root,
            only: sheets.as_ref(),
        };
        Self {
            pages: site
                .pages
                .iter()
                .map(|entry| entry.page.display.clone())
                .collect(),
            open,
            marked,
            families: assets.slow_families(),
        }
    }
}

fn statics(report: &Report) -> Counts {
    let mut counts = Counts::new();
    for found in &report.static_findings {
        *counts
            .entry((found.rule.to_string(), found.path.to_string()))
            .or_default() += 1;
    }
    counts
}

fn new_finding(before: &Report, after: &Report, heavy: usize) -> Option<String> {
    let kind = |rule: &str, path: &str| {
        let ending = Path::new(path).extension()?.to_str()?;
        (rule == "large-asset").then(|| {
            if ending == "webp" {
                "png".to_owned()
            } else {
                ending.to_owned()
            }
        })
    };
    let by_kind = |report: &Report| {
        let mut counts = Counts::new();
        for ((rule, path), count) in statics(report) {
            let about = kind(&rule, &path).unwrap_or(path);
            *counts.entry((rule, about)).or_default() += count;
        }
        counts
    };
    let mut was = by_kind(before);
    let pictures = (pictures::RULE.to_owned(), "png".to_owned());
    *was.entry(pictures).or_default() += heavy;
    let (rule, about) = by_kind(after)
        .into_iter()
        .find(|(key, count)| *count > was.get(key).copied().unwrap_or_default())
        .map(|(key, _)| key)?;
    let known = statics(before);
    let place = statics(after)
        .into_keys()
        .filter(|(own, path)| *own == rule && kind(own, path).as_ref().unwrap_or(path) == &about)
        .min_by_key(|key| known.contains_key(key))
        .map_or(about, |(_, path)| path);
    Some(format!("{place} got a new {rule} finding"))
}

fn unminified(report: &Report) -> usize {
    report
        .results
        .iter()
        .map(|result| result.hints.unminified.len())
        .sum()
}

struct Drop {
    target: String,
    said: String,
    noisy: bool,
}

fn drops(before: &[TargetResult], after: &[TargetResult]) -> Vec<Drop> {
    let mut found = Vec::new();
    let known = by_page(before);
    for now in after {
        let Some(was) = known.get(&(now.target.as_str(), now.form_factor.name())) else {
            continue;
        };
        for category in CATEGORIES {
            let (Some(before), Some(after)) = (
                was.median.scores.get(category),
                now.median.scores.get(category),
            ) else {
                continue;
            };
            let noisy = category == "performance";
            let points = ((before - after) * 1000.0).round() / 10.0;
            if points > if noisy { NOISE } else { ROUNDING } {
                found.push(Drop {
                    target: now.target.clone(),
                    said: format!(
                        "{} on {} went from {} to {}",
                        metric_label(category),
                        now.key(),
                        format_score(*before),
                        format_score(*after)
                    ),
                    noisy,
                });
            }
        }
    }
    found
}

struct Ledger<'a> {
    originals: Files,
    now: Files,
    lost: BTreeSet<PathBuf>,
    unsure: Option<PathBuf>,
    modes: BTreeMap<PathBuf, Option<u32>>,
    journal: Option<&'a Journal>,
    swaps: Vec<&'a Swap>,
    swapped: BTreeMap<PathBuf, Option<u32>>,
}

fn text_of(path: &Path) -> Option<Vec<u8>> {
    read_file(path).ok().flatten()
}

impl Ledger<'_> {
    fn bring(&mut self, wanted: &[&Swap]) -> Result<()> {
        if wanted.is_empty() && self.swapped.is_empty() {
            return Ok(());
        }
        if let Some(journal) = self.journal.filter(|_| self.swapped.is_empty()) {
            journal.note_pictures(&self.swaps)?;
        }
        for swap in &self.swaps {
            let is_wanted = wanted.contains(swap);
            if is_wanted {
                let mode = *self
                    .swapped
                    .entry(swap.new.clone())
                    .or_insert_with(|| mode_of(&swap.old));
                if text_of(&swap.new).as_ref() != Some(&swap.made) {
                    create(&swap.new, &swap.made, mode, &put_back)
                        .with_context(|| format!("cannot write {}", swap.new.display()))?;
                }
            }
            if !(is_wanted && swap.goes) {
                self.bring_back(swap)
                    .with_context(|| format!("cannot write {}", swap.old.display()))?;
            }
        }
        Ok(())
    }

    fn bring_back(&self, swap: &Swap) -> std::io::Result<()> {
        match self.swapped.get(&swap.new) {
            Some(mode) if std::fs::symlink_metadata(&swap.old).is_err() => {
                create(&swap.old, &swap.before, *mode, &put_back)
            }
            _ => Ok(()),
        }
    }

    fn take_away(&self, wanted: &[&Swap]) -> Result<()> {
        for swap in &self.swaps {
            let is_wanted = wanted.contains(swap);
            let (path, bytes) = if is_wanted && swap.goes {
                (&swap.old, &swap.before)
            } else if !is_wanted && self.swapped.contains_key(&swap.new) {
                (&swap.new, &swap.made)
            } else {
                continue;
            };
            if path.exists() {
                rasp_write::remove(path, bytes)
                    .with_context(|| format!("cannot delete {}", path.display()))?;
            }
        }
        Ok(())
    }

    fn write(&mut self, next: Files) -> Result<()> {
        let next: Files = next
            .into_iter()
            .filter(|(path, text)| {
                !self.lost.contains(path) && self.now.get(path).is_some_and(|now| now != text)
            })
            .collect();
        if next.is_empty() {
            return Ok(());
        }
        if let Some(journal) = self.journal {
            journal.note(&self.originals, &next)?;
        }
        for (path, text) in next {
            let found = read_file(&path)
                .and_then(|found| found.ok_or_else(|| ErrorKind::NotFound.into()))
                .with_context(|| format!("cannot read {}", path.display()))?;
            if found != text.as_bytes() {
                if self.now.get(&path).map(String::as_bytes) != Some(&found) {
                    bail!(
                        "{} changed while rasp was fixing the site, so rasp left it as it is",
                        path.display()
                    );
                }
                _ = self
                    .modes
                    .entry(path.clone())
                    .or_insert_with(|| mode_of(&path));
                crate::write::update(&path, &found, &text)
                    .inspect_err(|error| {
                        if error.kind() != ErrorKind::NotFound {
                            self.unsure = Some(path.clone());
                        }
                    })
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
            drop(self.now.insert(path, text));
        }
        Ok(())
    }

    fn written_by_the_build(&mut self) -> BTreeSet<PathBuf> {
        let taken: BTreeSet<PathBuf> = self
            .now
            .iter()
            .filter(|(path, now)| {
                let original = self.originals.get(*path);
                original != Some(*now)
                    && !self.lost.contains(*path)
                    && text_of(path).is_some_and(|found| {
                        Some(found.as_slice()) == original.map(String::as_bytes)
                    })
            })
            .map(|(path, _)| path.clone())
            .collect();
        self.lost.extend(taken.iter().cloned());
        taken
    }

    fn changed_by_the_build(&self) -> Option<String> {
        let changed: Vec<String> = self
            .now
            .iter()
            .filter(|(path, now)| {
                self.originals.get(*path) != Some(*now)
                    && !self.lost.contains(*path)
                    && text_of(path).is_some_and(|found| {
                        found != now.as_bytes()
                            && self.originals.get(*path).map(String::as_bytes) != Some(&found)
                    })
            })
            .map(|(path, _)| path.display().to_string())
            .collect();
        (!changed.is_empty()).then(|| {
            format!(
                "the build changes sources itself, so rasp cannot tell its own edits in {} from those; look at them with git diff",
                changed.join(", ")
            )
        })
    }

    fn deleted_by_the_build(&self) -> Option<String> {
        let gone: Vec<String> = self
            .now
            .keys()
            .filter(|path| {
                std::fs::symlink_metadata(path)
                    .is_err_and(|error| error.kind() == ErrorKind::NotFound)
            })
            .map(|path| path.display().to_string())
            .collect();
        (!gone.is_empty()).then(|| format!("the build deletes {}", gone.join(", ")))
    }

    fn restore(&mut self) -> Vec<(PathBuf, std::io::Error)> {
        let mut left = Vec::new();
        for swap in &self.swaps {
            if let Err(error) = self.bring_back(swap) {
                left.push((swap.old.clone(), error));
            }
        }
        for (path, original) in &self.originals {
            let Some(now) = self
                .now
                .get(path)
                .filter(|now| *now != original || self.unsure.as_ref() == Some(path))
                .filter(|_| !self.lost.contains(path))
            else {
                continue;
            };
            let back = match read_file(path) {
                Ok(Some(found)) if found == original.as_bytes() => Ok(()),
                Ok(Some(_)) if now == original => Ok(()),
                Ok(Some(_)) => crate::write::update(path, now, original),
                Ok(None) => {
                    let mode = self.modes.get(path).copied().flatten();
                    create(path, original.as_bytes(), mode, &put_back)
                }
                Err(error) => Err(error),
            };
            if let Err(error) = back {
                left.push((path.clone(), error));
            }
        }
        self.now.clone_from(&self.originals);
        if left.is_empty() {
            for swap in &self.swaps {
                if self.swapped.contains_key(&swap.new)
                    && text_of(&swap.new).as_ref() == Some(&swap.made)
                    && let Err(error) = rasp_write::remove(&swap.new, &swap.made)
                {
                    left.push((swap.new.clone(), error));
                }
            }
        }
        left
    }

    fn not_put_back(&self, path: &Path, error: &std::io::Error) -> String {
        let kept = self.journal.zip(self.originals.get(path)).map_or_else(
            String::new,
            |(journal, before)| {
                journal.keep(path, before).map_or_else(
                    |error| format!("; {error}"),
                    |place| format!("; the text from before the fixes is in {place}"),
                )
            },
        );
        format!("{}: {error}{kept}", path.display())
    }

    fn is_in_place(&self) -> Result<()> {
        for (path, now) in &self.now {
            if !self.lost.contains(path) && text_of(path).as_deref() != Some(now.as_bytes()) {
                bail!("{} changed while rasp was checking it", path.display());
            }
        }
        Ok(())
    }
}

pub(crate) fn build(command: &str, root: &Path, journal: Option<&Journal>) -> Result<()> {
    progress(&format!("rasp audit: running {command}"));
    let mut shell = Command::new(crate::hooks::run::shell());
    _ = shell.arg("-c").current_dir(root);
    crate::hooks::run::give_script(&mut shell, command);
    let finished =
        crate::child::run_build(&mut shell, journal.map_or_else(Stdio::null, Journal::held))
            .with_context(|| format!("cannot run {command}"))?;
    if finished.status.success() {
        return Ok(());
    }
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&finished.stdout),
        String::from_utf8_lossy(&finished.stderr)
    );
    let tail = telling(&said);
    bail!(
        "{command} failed in {} ({}){}{tail}",
        root.display(),
        finished.status,
        if tail.is_empty() {
            " and said nothing"
        } else {
            ": "
        }
    )
}

fn telling(said: &str) -> String {
    let lines: Vec<&str> = said
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let of_npm = |line: &str| line.trim_start().to_ascii_lowercase().starts_with("npm ");
    let tells = |line: &str| {
        let line = line.to_ascii_lowercase();
        line.match_indices("error").any(|(at, word)| {
            let after = line.get(at + word.len()..).unwrap_or_default();
            let before = line.get(..at).unwrap_or_default();
            let count = before.split_whitespace().next_back();
            !matches!(count, Some("0" | "no" | "without"))
                && !before.ends_with(['/', '\\', '-', '_', '.'])
                && !after.starts_with(['/', '\\', '-', '_', '.'])
        })
    };
    let last = lines.len().saturating_sub(SAID);
    let first = lines
        .iter()
        .take(last)
        .position(|line| !of_npm(line) && tells(line));
    let Some(first) = first else {
        return lines.get(last..).unwrap_or_default().join("\n");
    };
    let early = lines.iter().skip(first).take(EARLY.min(last - first));
    let end = lines.iter().skip(last);
    early
        .chain((last - first > EARLY).then_some(&"..."))
        .chain(end)
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

struct Attempt {
    report: Report,
    trouble: Option<String>,
    remaining: BTreeSet<usize>,
    rewritten: BTreeSet<usize>,
}

impl Attempt {
    fn is_good(&self) -> bool {
        self.trouble.is_none() && self.remaining.is_empty() && self.rewritten.is_empty()
    }
}

pub(crate) struct Trial<'a> {
    case: &'a Case<'a>,
    plan: &'a Plan,
    first: &'a Report,
    signs: Signs,
    ledger: Ledger<'a>,
    tried: BTreeSet<usize>,
    site: &'a Site,
}

pub(crate) struct Verdict {
    pub(crate) report: Report,
    pub(crate) undone: BTreeMap<usize, String>,
}

impl<'a> Trial<'a> {
    pub(crate) fn new(
        case: &'a Case<'a>,
        plan: &'a Plan,
        first: &'a Report,
        site: &'a Site,
    ) -> Self {
        let originals = plan.render(&BTreeSet::new());
        Self {
            case,
            plan,
            first,
            signs: Signs::of(site, case, first),
            ledger: Ledger {
                now: originals.clone(),
                originals,
                lost: BTreeSet::new(),
                unsure: None,
                modes: BTreeMap::new(),
                journal: case.journal,
                swaps: plan
                    .fixes
                    .iter()
                    .filter_map(|planned| planned.swap.as_deref())
                    .collect(),
                swapped: BTreeMap::new(),
            },
            tried: BTreeSet::new(),
            site,
        }
    }

    pub(crate) fn run(mut self) -> Result<Verdict> {
        let settled = self.settle().and_then(|verdict| {
            self.ledger.is_in_place()?;
            Ok(verdict)
        });
        let left = if settled.is_err() {
            self.ledger.restore()
        } else {
            Vec::new()
        };
        if let Some(journal) = self.case.journal.filter(|_| left.is_empty()) {
            let checked = settled.as_ref().map_or(0, |verdict| {
                self.plan.fixes.len().saturating_sub(verdict.undone.len())
            });
            journal.clear(checked);
        }
        match settled {
            Ok(verdict) => Ok(verdict),
            Err(error) => {
                let rebuilt = self.case.build.is_none_or(|command| {
                    build(command, self.case.root, self.case.journal).is_ok()
                });
                Err(error.context(if !left.is_empty() {
                    format!(
                        "rasp could not finish, and could not put back {}",
                        left.iter()
                            .map(|(path, error)| self.ledger.not_put_back(path, error))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                } else if rebuilt {
                    "rasp put the files back".to_owned()
                } else {
                    "rasp put the files back, but the site does not build any more".to_owned()
                }))
            }
        }
    }

    fn units(&self) -> Vec<BTreeSet<usize>> {
        let mut unit_of: Vec<usize> = (0..self.plan.fixes.len()).collect();
        let first = |unit_of: &[usize], mut at: usize| {
            while let Some(next) = unit_of.get(at).filter(|next| **next != at) {
                at = *next;
            }
            at
        };
        let mut on: BTreeMap<(&str, usize), usize> = BTreeMap::new();
        for (at, planned) in self.plan.fixes.iter().enumerate() {
            for (page, _) in planned.covers.iter().filter(|_| planned.group) {
                let other = *on.entry((planned.fix.rule, *page)).or_insert(at);
                let (one, two) = (first(&unit_of, at), first(&unit_of, other));
                if let Some(unit) = unit_of.get_mut(one.max(two)) {
                    *unit = one.min(two);
                }
            }
        }
        let mut units: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for at in 0..unit_of.len() {
            _ = units.entry(first(&unit_of, at)).or_default().insert(at);
        }
        units.into_values().collect()
    }

    fn settle(&mut self) -> Result<Verdict> {
        const MOST_TRIES: usize = 30;
        let mut keep: BTreeSet<usize> = BTreeSet::new();
        let mut undone: BTreeMap<usize, String> = BTreeMap::new();
        let mut last = None;
        let mut tries = 0;
        let known = self.case.journal.map_or_default(Journal::failed);
        let mut failed = known.clone();
        let (later, first): (Vec<_>, Vec<_>) = self.units().into_iter().partition(|unit| {
            !known.is_empty()
                && unit
                    .iter()
                    .filter_map(|at| self.plan.key(*at))
                    .any(|key| known.contains(&key))
        });
        let mut waiting = vec![later, first];
        while let Some(units) = waiting.pop() {
            let group: BTreeSet<usize> = units.iter().flatten().copied().collect();
            if group.is_empty() {
                continue;
            }
            if tries == MOST_TRIES {
                undone.extend(group.into_iter().map(|at| {
                    let reason = format!(
                        "one of the fixes left does not help, and rasp stopped looking for it after {MOST_TRIES} tries; run --fix again to go on"
                    );
                    (at, reason)
                }));
                continue;
            }
            tries += 1;
            let attempt = self.attempt(&keep.union(&group).copied().collect())?;
            if attempt.is_good() {
                keep.extend(group);
                last = Some(attempt);
                continue;
            }
            if !attempt.rewritten.is_empty() {
                let dropped: BTreeSet<usize> = self
                    .units()
                    .into_iter()
                    .filter(|unit| !unit.is_disjoint(&attempt.rewritten))
                    .flatten()
                    .collect();
                keep.retain(|at| !dropped.contains(at));
                undone.extend(dropped.iter().map(|at| {
                    let reason = if attempt.rewritten.contains(at) {
                        REWRITTEN
                    } else {
                        TOGETHER
                    };
                    (*at, reason.to_owned())
                }));
                waiting.push(
                    units
                        .into_iter()
                        .filter(|unit| unit.is_disjoint(&dropped))
                        .collect(),
                );
                continue;
            }
            let (mut blamed, mut clear): (Vec<_>, Vec<_>) = units
                .into_iter()
                .partition(|unit| !unit.is_disjoint(&attempt.remaining));
            if blamed.is_empty() {
                blamed = std::mem::take(&mut clear);
            }
            if let [only] = blamed.as_slice() {
                let reason = attempt.trouble.unwrap_or_else(|| {
                    if only.is_disjoint(&attempt.remaining) {
                        "it brings back a finding that another fix removes".to_owned()
                    } else {
                        STILL.to_owned()
                    }
                });
                undone.extend(only.iter().map(|at| (*at, reason.clone())));
                failed.extend(only.iter().filter_map(|at| self.plan.key(*at)));
            } else {
                let second = blamed.split_off(blamed.len().div_ceil(2));
                waiting.push(second);
                waiting.push(blamed);
            }
            waiting.push(clear);
        }
        let report = match last.filter(|_| self.tried == keep) {
            Some(last) => last.report,
            None => self.confirmed(keep, &mut undone)?,
        };
        if let Some(journal) = self.case.journal {
            if !failed.is_empty() {
                for key in (0..self.plan.fixes.len())
                    .filter(|at| !undone.contains_key(at))
                    .filter_map(|at| self.plan.key(at))
                {
                    _ = failed.remove(&key);
                }
            }
            journal.remember(&failed);
        }
        Ok(Verdict { report, undone })
    }

    fn confirmed(
        &mut self,
        keep: BTreeSet<usize>,
        undone: &mut BTreeMap<usize, String>,
    ) -> Result<Report> {
        let attempt = self.attempt(&keep)?;
        if keep.is_empty() || attempt.is_good() {
            return Ok(attempt.report);
        }
        let reason = attempt.trouble.unwrap_or_else(|| STILL.to_owned());
        undone.extend(keep.into_iter().map(|at| (at, reason.clone())));
        Ok(self.attempt(&BTreeSet::new())?.report)
    }

    fn swaps(&self, keep: &BTreeSet<usize>) -> Vec<&'a Swap> {
        keep.iter()
            .filter_map(|at| self.plan.fixes.get(*at)?.swap.as_deref())
            .collect()
    }

    fn attempt(&mut self, keep: &BTreeSet<usize>) -> Result<Attempt> {
        let next = self.plan.render(keep);
        let swaps = self.swaps(keep);
        self.ledger.bring(&swaps)?;
        self.ledger.write(next)?;
        self.ledger.take_away(&swaps)?;
        self.tried.clone_from(keep);
        let failed = |trouble: String| Attempt {
            report: Report::default(),
            trouble: Some(trouble),
            remaining: BTreeSet::new(),
            rewritten: BTreeSet::new(),
        };
        if let Some(command) = self.case.build
            && let Err(error) = build(command, self.case.root, self.case.journal)
        {
            if keep.is_empty() {
                return Err(error);
            }
            if let Some(changed) = self.ledger.changed_by_the_build() {
                bail!("{error:#}\nand {changed}");
            }
            return Ok(failed(format!("{error:#}")));
        }
        if let Some(changed) = self.ledger.changed_by_the_build() {
            bail!(changed);
        }
        if let Some(gone) = self.ledger.deleted_by_the_build() {
            bail!(gone);
        }
        let rewritten = self.ledger.written_by_the_build();
        if !rewritten.is_empty() {
            return Ok(Attempt {
                rewritten: (0..)
                    .zip(&self.plan.fixes)
                    .filter(|(_, planned)| {
                        planned.files().any(|(path, _)| rewritten.contains(path))
                    })
                    .map(|(at, _)| at)
                    .collect(),
                trouble: None,
                ..failed(String::new())
            });
        }
        progress(&format!(
            "rasp audit: auditing again with {}",
            fixes(keep.len())
        ));
        let mut report = (self.case.again)(None)?;
        let site = Site::load(
            self.case.folders,
            self.case.root,
            &self.case.web.static_audit,
            Kinds::Known(&self.site.homes),
        )?;
        let signs = Signs::of(&site, self.case, &report);
        let heavy = swaps.iter().filter(|swap| !swap.goes).count();
        let trouble = self.worse(&mut report, &signs, heavy)?;
        let remaining = if trouble.is_none() {
            self.remaining(keep, &report, &signs, &site)
        } else {
            BTreeSet::new()
        };
        Ok(Attempt {
            report,
            trouble,
            remaining,
            rewritten: BTreeSet::new(),
        })
    }

    fn worse(&self, report: &mut Report, signs: &Signs, heavy: usize) -> Result<Option<String>> {
        if let Some(page) = self.signs.pages.difference(&signs.pages).next() {
            return Ok(Some(format!("{page} is gone")));
        }
        if let Some(new) = new_finding(self.first, report, heavy) {
            return Ok(Some(new));
        }
        let key = |failure: &Failure| (failure.target.clone(), failure.form_factor);
        let failed: Vec<_> = self.first.failed.iter().map(key).collect();
        if let Some(failure) = report
            .failed
            .iter()
            .find(|failure| !failed.contains(&key(failure)))
        {
            return Ok(Some(format!(
                "{} could not be audited: {}",
                failure.page(),
                failure.message
            )));
        }
        let found = drops(&self.first.results, &report.results);
        if let Some(certain) = found.iter().find(|drop| !drop.noisy) {
            return Ok(Some(certain.said.clone()));
        }
        if found.is_empty() {
            return Ok(None);
        }
        let targets: BTreeSet<String> = found.into_iter().map(|drop| drop.target).collect();
        progress(&format!(
            "rasp audit: performance looks lower on {}, measuring again",
            plural(targets.len(), "page")
        ));
        *report = (self.case.again)(Some((&targets, report)))?;
        Ok(drops(&self.first.results, &report.results)
            .into_iter()
            .next()
            .map(|drop| drop.said))
    }

    fn remaining(
        &self,
        keep: &BTreeSet<usize>,
        report: &Report,
        signs: &Signs,
        site: &Site,
    ) -> BTreeSet<usize> {
        let kept = || {
            keep.iter()
                .filter_map(|at| Some((*at, self.plan.fixes.get(*at)?)))
        };
        let mut cured = Counts::new();
        let mut swapped: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, planned) in kept() {
            match &planned.cure {
                Cure::Pages(pages) => {
                    for (page, count) in pages {
                        *cured
                            .entry((planned.fix.rule.to_owned(), page.clone()))
                            .or_default() += count;
                    }
                }
                Cure::Font(family) => *swapped.entry(family).or_default() += 1,
                Cure::Picture | Cure::Config => {}
            }
        }
        let slow =
            |signs: &Signs, family: &str| signs.families.get(family).copied().unwrap_or_default();
        let count =
            |counts: &Counts, key: &(String, String)| counts.get(key).copied().unwrap_or_default();
        let (static_before, static_after) = (statics(self.first), statics(report));
        let still = |rule: &str, page: &String| {
            let key = (rule.to_owned(), page.clone());
            let was = count(&static_before, &key);
            let audit = ONCE_A_PAGE
                .iter()
                .find(|(own, _)| *own == rule)
                .map(|(_, audit)| *audit);
            count(&signs.open, &key) + count(&cured, &key) > count(&self.signs.open, &key)
                || (was > 0 && count(&static_after, &key) == was)
                || audit.is_some_and(|audit| {
                    let named = self.case.names.get(page);
                    report.problems.iter().any(|problem| {
                        problem.audit == audit
                            && named.is_some_and(|name| problem.pages.contains(name))
                    })
                })
        };
        let all: BTreeSet<usize> = kept()
            .filter(|(_, planned)| match &planned.cure {
                Cure::Pages(pages) => pages.keys().any(|page| still(planned.fix.rule, page)),
                Cure::Font(family) => {
                    let cured = swapped.get(family.as_str()).copied().unwrap_or_default();
                    slow(signs, family) + cured > slow(&self.signs, family)
                }
                Cure::Picture => planned.swap.as_ref().is_some_and(|swap| {
                    let seen = super::journal::below(self.case.root, &swap.shown);
                    let count = |site: &Site| -> usize {
                        let shown = site.pages.iter().map(|entry| showing(site, entry, &seen));
                        shown.map(|images| images.len()).sum()
                    };
                    let (was, now) = (count(self.site), count(site));
                    let finding = (pictures::RULE.to_owned(), swap.shown.clone());
                    (was > 0 && now >= was)
                        || (swap.goes && (now > 0 || static_after.contains_key(&finding)))
                }),
                Cure::Config => unminified(report) >= unminified(self.first),
            })
            .map(|(at, _)| at)
            .collect();
        let marks = |planned: &'a Planned| {
            planned
                .covers
                .iter()
                .filter_map(|(page, about)| mark(self.site, planned.fix.rule, *page, *about))
        };
        let mut wanted = Marked::new();
        for key in kept().flat_map(|(_, planned)| marks(planned)) {
            *wanted.entry(key).or_default() += 1;
        }
        let of = |marked: &Marked, key: &(String, String, String)| {
            marked.get(key).copied().unwrap_or_default()
        };
        let certain: BTreeSet<usize> = all
            .iter()
            .copied()
            .filter(|at| {
                self.plan.fixes.get(*at).is_some_and(|planned| {
                    planned.covers.is_empty()
                        || marks(planned).any(|key| {
                            of(&signs.marked, &key) + of(&wanted, &key)
                                > of(&self.signs.marked, &key)
                        })
                })
            })
            .collect();
        if certain.is_empty() { all } else { certain }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ledger, drops};
    use crate::audit::budget::TargetResult;

    fn scored(category: &str, score: f64) -> Vec<TargetResult> {
        let mut result = TargetResult::default();
        _ = result.median.scores.insert(category.to_owned(), score);
        vec![result]
    }

    #[test]
    fn a_drop_counts_beyond_the_noise() {
        let count = |category: &str, before: f64, after: f64| {
            drops(&scored(category, before), &scored(category, after)).len()
        };
        assert_eq!(count("performance", 0.90, 0.88), 0, "noise");
        assert_eq!(count("performance", 0.90, 0.87), 0, "three points");
        assert_eq!(count("performance", 0.90, 0.86), 1, "four points");
        assert_eq!(count("performance", 0.90, 0.80), 1, "real");
        assert_eq!(count("performance", 0.80, 0.95), 0, "better");
        assert_eq!(count("seo", 1.0, 0.98), 1, "a category without noise");
    }

    #[test]
    fn a_file_that_someone_else_changed_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.html");
        std::fs::write(&path, "one").unwrap();
        let files = |text: &str| std::iter::once((path.clone(), text.to_owned())).collect();
        let mut ledger = Ledger {
            originals: files("one"),
            now: files("one"),
            lost: std::collections::BTreeSet::new(),
            unsure: None,
            modes: std::collections::BTreeMap::new(),
            journal: None,
            swaps: Vec::new(),
            swapped: std::collections::BTreeMap::new(),
        };
        ledger.write(files("two")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two", "written");
        std::fs::write(&path, "theirs").unwrap();
        assert!(ledger.write(files("three")).is_err(), "refused");
        let left = ledger.restore();
        assert_eq!(left.len(), 1, "not put back");
        assert!(left[0].1.to_string().contains("changed while"), "{left:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs", "kept");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(ledger.restore().len(), 0);
        assert!(!path.exists(), "someone took it away");
        ledger.unsure = Some(path.clone());
        assert_eq!(ledger.restore().len(), 0);
        let now = std::fs::read_to_string(&path).unwrap();
        assert_eq!(now, "one", "a save that failed took it away");
    }
}
