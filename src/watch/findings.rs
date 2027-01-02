use std::collections::{BTreeMap, BTreeSet};

use clap::ValueEnum;

use super::runs::Answer;
use crate::diagnostic::{Diagnostic, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub(crate) enum Engine {
    Check,
    Lint,
    Deadcode,
}

impl Engine {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Lint => "lint",
            Self::Deadcode => "deadcode",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Source {
    pub(super) engine: Engine,
    pub(super) unit: String,
}

impl Source {
    pub(super) const fn of(engine: Engine) -> Self {
        Self {
            engine,
            unit: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Covered {
    Everything,
    Files(BTreeSet<String>),
}

impl Covered {
    pub(super) fn extend(&mut self, more: impl Iterator<Item = String>) {
        if let Self::Files(files) = self {
            files.extend(more);
        }
    }

    fn holds(&self, file: &str) -> bool {
        match self {
            Self::Everything => true,
            Self::Files(files) => files.contains(file),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) message: String,
    pub(super) certain: bool,
    pub(super) files: Covered,
}

impl Failure {
    pub(super) fn must_be_told(&self) -> bool {
        self.message.starts_with(crate::keep::NOT_CHANGED)
            || [rasp_write::KEPT, crate::write::NOT_TAKEN_BACK]
                .iter()
                .any(|text| self.message.contains(text))
    }
}

#[derive(Debug, Default)]
pub(super) struct Findings {
    by_file: BTreeMap<Source, BTreeMap<String, Vec<Diagnostic>>>,
    failures: BTreeMap<Source, Vec<Failure>>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Difference {
    before: Vec<Diagnostic>,
    after: Vec<Diagnostic>,
    gone: BTreeSet<String>,
    pub(super) failures: Vec<Failure>,
}

impl Difference {
    pub(super) const fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty() && self.failures.is_empty()
    }

    pub(super) fn changes_nothing(&self) -> bool {
        self.failures.is_empty()
            && !self.moves_findings()
            && self.clone().changes() == Changes::default()
    }

    pub(super) fn moves_findings(&self) -> bool {
        places(&self.after) != places(&self.before)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Changes {
    pub(super) new: Vec<Diagnostic>,
    pub(super) fixed: Vec<Diagnostic>,
}

fn places(found: &[Diagnostic]) -> BTreeSet<(&str, usize, usize, &str)> {
    found
        .iter()
        .map(|at| (&*at.path, at.line, at.column, &*at.rule))
        .collect()
}

fn keep_unproven(
    files: &mut BTreeMap<String, Vec<Diagnostic>>,
    before: &mut BTreeMap<String, Vec<Diagnostic>>,
    is_unproven: impl Fn(&Diagnostic) -> bool,
) {
    for (path, known) in before.iter_mut() {
        let mut found = files.get(path).cloned().unwrap_or_default();
        let unproven: Vec<Diagnostic> = known
            .extract_if(.., |known| {
                if !is_unproven(known) {
                    return false;
                }
                let same = found
                    .iter()
                    .position(|new| new.rule == known.rule && new.message == known.message);
                if let Some(same) = same {
                    drop(found.swap_remove(same));
                }
                same.is_none()
            })
            .collect();
        if !unproven.is_empty() {
            files.entry(path.clone()).or_default().extend(unproven);
        }
    }
}

impl Findings {
    pub(super) fn replace(
        &mut self,
        answer: Answer,
        skip: &BTreeSet<String>,
        difference: &mut Difference,
    ) {
        let Answer {
            source,
            covered,
            found,
            mut failed,
            left_out,
            not_reached,
        } = answer;
        failed.extend(left_out);
        failed.retain_mut(|failure| match &mut failure.files {
            Covered::Everything => true,
            Covered::Files(files) => {
                files.retain(|file| !skip.contains(file));
                !files.is_empty()
            }
        });
        let files = self.by_file.entry(source.clone()).or_default();
        let stale: Vec<String> = match &covered {
            Covered::Everything => files.keys().cloned().collect(),
            Covered::Files(covered) => covered.iter().cloned().collect(),
        };
        let mut before: BTreeMap<String, Vec<Diagnostic>> = stale
            .into_iter()
            .filter(|file| !skip.contains(file))
            .filter_map(|file| files.remove_entry(&file))
            .collect();
        for diagnostic in found {
            if skip.contains(diagnostic.path.as_str()) {
                continue;
            }
            if !covered.holds(&diagnostic.path)
                && !before.contains_key(diagnostic.path.as_str())
                && let Some(known) = files.remove(diagnostic.path.as_str())
            {
                drop(before.insert(diagnostic.path.to_string(), known));
            }
            let slot = files.entry(diagnostic.path.to_string()).or_default();
            if !slot.contains(&diagnostic) {
                slot.push(diagnostic.clone());
                difference.after.push(diagnostic);
            }
        }
        keep_unproven(files, &mut before, |known| {
            let still_there = |lines: &BTreeSet<String>| {
                known
                    .source
                    .as_ref()
                    .is_none_or(|line| lines.contains(line.trim()))
            };
            let is_waiting = !crate::tools::stops_the_build(&known.rule)
                && not_reached
                    .get(known.path.as_str())
                    .is_some_and(still_there);
            is_waiting
                || failed
                    .iter()
                    .any(|failure| failure.certain && failure.files.holds(&known.path))
        });
        difference.before.extend(before.into_values().flatten());
        self.replace_failures(source, &covered, failed, difference);
    }

    fn replace_failures(
        &mut self,
        source: Source,
        covered: &Covered,
        failed: Vec<Failure>,
        difference: &mut Difference,
    ) {
        let known = self.failures.entry(source).or_default();
        let earlier: Vec<String> = known.iter().map(|known| known.message.clone()).collect();
        retain_uncovered(known, covered);
        for failure in failed {
            if !earlier.contains(&failure.message) {
                difference.failures.push(failure.clone());
            }
            known.push(failure);
        }
    }

    pub(super) fn forget_file(&mut self, file: &str, difference: &mut Difference) {
        _ = difference.gone.insert(file.to_owned());
        for files in self.by_file.values_mut() {
            difference
                .before
                .extend(files.remove(file).unwrap_or_default());
        }
        let gone = Covered::Files(BTreeSet::from([file.to_owned()]));
        for failures in self.failures.values_mut() {
            retain_uncovered(failures, &gone);
        }
    }

    pub(super) fn has_any_of_lint(&self, file: &str) -> bool {
        let mut of_lint = self
            .by_file
            .iter()
            .filter(|(source, _)| source.engine == Engine::Lint);
        of_lint.any(|(_, files)| files.contains_key(file))
    }

    pub(super) fn has_any_in(&self, file: &str) -> bool {
        self.by_file.values().any(|files| files.contains_key(file))
    }

    pub(super) fn has_unchecked_projects(&self) -> bool {
        self.failures.iter().any(|(source, failures)| {
            source.engine != Engine::Deadcode
                && failures
                    .iter()
                    .any(|failure| failure.certain && matches!(failure.files, Covered::Everything))
        })
    }

    pub(super) fn units(&self) -> BTreeSet<String> {
        self.by_file
            .keys()
            .filter(|source| source.engine == Engine::Deadcode)
            .map(|source| source.unit.clone())
            .collect()
    }

    pub(super) fn keep_units(&mut self, units: &BTreeSet<String>, difference: &mut Difference) {
        let gone = |source: &Source| {
            source.engine == Engine::Deadcode
                && !source.unit.is_empty()
                && !units.contains(&source.unit)
        };
        for (_, files) in self.by_file.extract_if(.., |source, _| gone(source)) {
            difference.before.extend(files.into_values().flatten());
        }
        self.failures.retain(|source, _| !gone(source));
    }

    pub(super) fn remaining(&self) -> Vec<&Diagnostic> {
        let mut all: Vec<&Diagnostic> = self
            .by_file
            .values()
            .flat_map(BTreeMap::values)
            .flatten()
            .collect();
        all.sort();
        all
    }

    pub(super) fn unchecked(&self) -> Vec<&str> {
        let mut messages: Vec<&str> = self
            .failures
            .values()
            .flatten()
            .filter(|failure| failure.certain)
            .map(|failure| failure.message.as_str())
            .collect();
        messages.sort_unstable();
        messages.dedup();
        messages
    }
}

fn retain_uncovered(failures: &mut Vec<Failure>, covered: &Covered) {
    failures.retain_mut(|failure| match (covered, &mut failure.files) {
        (Covered::Everything, _) => false,
        (Covered::Files(_), Covered::Everything) => true,
        (Covered::Files(done), Covered::Files(files)) => {
            files.retain(|file| !done.contains(file));
            !files.is_empty()
        }
    });
}

type Identity<'a> = (Option<&'a str>, &'a str, Severity, &'a str, Option<&'a str>);

fn take_equal(
    new: &mut Vec<Diagnostic>,
    fixed: &mut Vec<Diagnostic>,
    identity: impl Fn(&Diagnostic) -> Identity<'_>,
) {
    let mut known: BTreeMap<Identity<'_>, usize> = BTreeMap::new();
    for diagnostic in fixed.iter() {
        *known.entry(identity(diagnostic)).or_default() += 1;
    }
    let mut matched: BTreeMap<Identity<'_>, usize> = BTreeMap::new();
    let kept: Vec<bool> = new
        .iter()
        .map(|diagnostic| {
            let key = identity(diagnostic);
            let left = known.get_mut(&key).filter(|left| **left > 0);
            let Some(left) = left else { return true };
            *left -= 1;
            *matched.entry(key).or_default() += 1;
            false
        })
        .collect();
    let gone: Vec<bool> = fixed
        .iter()
        .map(|diagnostic| {
            let Some(left) = matched
                .get_mut(&identity(diagnostic))
                .filter(|left| **left > 0)
            else {
                return true;
            };
            *left -= 1;
            false
        })
        .collect();
    let mut kept = kept.into_iter();
    new.retain(|_| kept.next().unwrap_or(true));
    let mut gone = gone.into_iter();
    fixed.retain(|_| gone.next().unwrap_or(true));
}

impl Difference {
    pub(super) fn changes(self) -> Changes {
        let (mut new, mut fixed) = (self.after, self.before);
        take_equal(&mut new, &mut fixed, |d| {
            (
                Some(&d.path),
                &d.rule,
                d.severity,
                &d.message,
                d.source.as_deref(),
            )
        });
        take_equal(&mut new, &mut fixed, |d| {
            (Some(&d.path), &d.rule, d.severity, &d.message, None)
        });
        let (mut moved, mut fixed): (Vec<_>, Vec<_>) = fixed
            .into_iter()
            .partition(|diagnostic| self.gone.contains(diagnostic.path.as_str()));
        take_equal(&mut new, &mut moved, |d| {
            (None, &d.rule, d.severity, &d.message, d.source.as_deref())
        });
        fixed.extend(moved);
        new.sort();
        fixed.sort();
        Changes { new, fixed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(path: &str, line: usize, message: &str) -> Diagnostic {
        Diagnostic {
            rule: "rule".into(),
            severity: Severity::Error,
            path: path.into(),
            line,
            column: 1,
            end_line: line,
            end_column: 2,
            message: message.into(),
            source: Some(format!("source of {message}").into()),
            fixable: false,
            unsafe_fix: false,
        }
    }

    fn files(names: &[&str]) -> Covered {
        Covered::Files(names.iter().map(|name| (*name).to_owned()).collect())
    }

    fn apply(state: &mut Findings, covered: &Covered, found: Vec<Diagnostic>) -> Changes {
        let mut difference = Difference::default();
        state.replace(
            Answer {
                source: Source::of(Engine::Check),
                covered: covered.clone(),
                found,
                failed: Vec::new(),
                left_out: Vec::new(),
                not_reached: BTreeMap::new(),
            },
            &BTreeSet::new(),
            &mut difference,
        );
        difference.changes()
    }

    #[test]
    fn a_finding_that_moves_to_another_line_is_neither_new_nor_fixed() {
        let mut state = Findings::default();
        let first = apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x"), finding("a", 2, "y")],
        );
        assert_eq!((first.new.len(), first.fixed.len()), (2, 0));
        let second = apply(&mut state, &files(&["a"]), vec![finding("a", 9, "x")]);
        assert_eq!(second.new, []);
        assert_eq!(second.fixed, [finding("a", 2, "y")]);
        assert_eq!(state.remaining(), [&finding("a", 9, "x")]);
    }

    #[test]
    fn the_same_finding_twice_counts_twice() {
        let mut state = Findings::default();
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x"), finding("a", 5, "x")],
        ));
        let changes = apply(&mut state, &files(&["a"]), vec![finding("a", 5, "x")]);
        assert_eq!((changes.new.len(), changes.fixed.len()), (0, 1));
    }

    #[test]
    fn files_outside_the_run_keep_their_findings() {
        let mut state = Findings::default();
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x"), finding("b", 1, "x")],
        ));
        let changes = apply(&mut state, &files(&["a"]), Vec::new());
        assert_eq!(changes.fixed, [finding("a", 1, "x")]);
        assert_eq!(state.remaining(), [&finding("b", 1, "x")]);
    }

    #[test]
    fn a_check_that_did_not_finish_proves_nothing_fixed() {
        let mut state = Findings::default();
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x"), finding("a", 2, "y")],
        ));
        let mut difference = Difference::default();
        state.replace(
            Answer {
                source: Source::of(Engine::Check),
                covered: files(&["a"]),
                found: vec![finding("a", 7, "x")],
                failed: vec![Failure {
                    message: "crashed".to_owned(),
                    certain: true,
                    files: files(&["a"]),
                }],
                left_out: Vec::new(),
                not_reached: BTreeMap::new(),
            },
            &BTreeSet::new(),
            &mut difference,
        );
        let changes = difference.changes();
        assert_eq!((changes.new.len(), changes.fixed.len()), (0, 0));
        assert_eq!(
            state.remaining(),
            [&finding("a", 2, "y"), &finding("a", 7, "x")]
        );
        assert_eq!(state.unchecked(), ["crashed"]);
        let changes = apply(&mut state, &files(&["a"]), vec![finding("a", 7, "x")]);
        assert_eq!(changes.fixed, [finding("a", 2, "y")]);
        assert_eq!(state.unchecked(), [""; 0]);
    }

    #[test]
    fn findings_wait_until_the_code_compiles_again() {
        let mut state = Findings::default();
        let error = |line| Diagnostic {
            rule: "rustc/E0308".into(),
            ..finding("a", line, "types")
        };
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![
                finding("a", 1, "x"),
                finding("a", 4, "z"),
                error(2),
                finding("b", 1, "y"),
            ],
        ));
        let mut difference = Difference::default();
        state.replace(
            Answer {
                source: Source::of(Engine::Check),
                covered: Covered::Everything,
                found: Vec::new(),
                failed: Vec::new(),
                left_out: Vec::new(),
                not_reached: BTreeMap::from([(
                    "a".to_owned(),
                    BTreeSet::from(["source of x".to_owned()]),
                )]),
            },
            &BTreeSet::new(),
            &mut difference,
        );
        let changes = difference.changes();
        assert_eq!(
            changes.fixed,
            [error(2), finding("a", 4, "z"), finding("b", 1, "y")]
        );
        assert_eq!(state.remaining(), [&finding("a", 1, "x")]);
    }

    #[test]
    fn a_renamed_file_keeps_its_findings() {
        let mut state = Findings::default();
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x")],
        ));
        let mut difference = Difference::default();
        state.forget_file("a", &mut difference);
        state.replace(
            Answer {
                source: Source::of(Engine::Check),
                covered: files(&["b"]),
                found: vec![finding("b", 1, "x")],
                failed: Vec::new(),
                left_out: Vec::new(),
                not_reached: BTreeMap::new(),
            },
            &BTreeSet::new(),
            &mut difference,
        );
        assert_eq!(difference.changes(), Changes::default());
        assert_eq!(state.remaining(), [&finding("b", 1, "x")]);
    }

    #[test]
    fn a_finding_that_moves_to_another_file_is_new_there() {
        let mut state = Findings::default();
        drop(apply(
            &mut state,
            &Covered::Everything,
            vec![finding("a", 1, "x")],
        ));
        let changes = apply(&mut state, &files(&["a", "b"]), vec![finding("b", 1, "x")]);
        assert_eq!(changes.new, [finding("b", 1, "x")]);
        assert_eq!(changes.fixed, [finding("a", 1, "x")]);
    }

    #[test]
    fn a_failure_stays_until_every_file_it_covers_was_checked() {
        let mut state = Findings::default();
        let source = Source::of(Engine::Lint);
        let failure = Failure {
            message: "the linter is missing".to_owned(),
            certain: true,
            files: files(&["a", "b"]),
        };
        let mut run = |covered: &Covered, failed: Vec<Failure>| {
            let mut difference = Difference::default();
            state.replace(
                Answer {
                    source: source.clone(),
                    covered: covered.clone(),
                    found: Vec::new(),
                    failed,
                    left_out: Vec::new(),
                    not_reached: BTreeMap::new(),
                },
                &BTreeSet::new(),
                &mut difference,
            );
            (difference.failures.len(), state.unchecked().len())
        };
        assert_eq!(run(&Covered::Everything, vec![failure]), (1, 1));
        assert_eq!(run(&files(&["a"]), Vec::new()), (0, 1));
        assert_eq!(run(&files(&["b"]), Vec::new()), (0, 0));
    }
}
