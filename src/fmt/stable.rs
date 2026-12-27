use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::LeftAlone;
use crate::tools::batches::Formatted;

pub(crate) const MAX_PASSES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Settled {
    Clean,
    Becomes { text: String, seen: Vec<u128> },
    Never,
    LeftAlone(String),
    Left(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Left(pub(crate) String);

impl std::fmt::Display for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the file {}", self.0)
    }
}

impl std::error::Error for Left {}

impl Settled {
    pub(crate) fn covers(&self, content: u128) -> bool {
        matches!(self, Self::Becomes { seen, .. } if seen.contains(&content))
    }

    pub(crate) fn known_for(self, content: u128) -> Self {
        match self {
            Self::Becomes { text, .. } if crate::cache::content(text.as_bytes()) == content => {
                Self::Clean
            }
            other => other,
        }
    }
}

pub(crate) struct Passes {
    texts: Vec<String>,
    runs: usize,
}

impl Passes {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            texts: vec![text.to_owned()],
            runs: 0,
        }
    }

    pub(crate) fn latest(&self) -> &str {
        self.texts.last().map_or("", String::as_str)
    }

    pub(crate) fn original(&self) -> &str {
        self.texts.first().map_or("", String::as_str)
    }

    pub(crate) fn record(&mut self, output: String) -> Option<Settled> {
        self.runs += 1;
        let Some(start) = self.texts.iter().position(|text| *text == output) else {
            self.texts.push(output);
            return (self.runs >= MAX_PASSES).then_some(Settled::Never);
        };
        let cycle = self.texts.get(start..).unwrap_or_default();
        let chosen = cycle
            .iter()
            .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
            .cloned()
            .unwrap_or(output);
        if self.texts.first() == Some(&chosen) {
            return Some(Settled::Clean);
        }
        Some(Settled::Becomes {
            text: chosen,
            seen: self
                .texts
                .iter()
                .map(|text| crate::cache::content(text.as_bytes()))
                .collect(),
        })
    }

    pub(crate) fn step(&mut self, output: Result<String>) -> Result<Option<Settled>> {
        let output = if self.texts.len() == 1 {
            output?
        } else {
            output.context("its formatted text could not be formatted again")?
        };
        Ok(self.record(output))
    }

    pub(crate) fn step_with(&mut self, output: Result<Formatted>) -> Result<Option<Settled>> {
        let (output, again) = match output {
            Ok(Formatted {
                text,
                settled,
                passes,
            }) => {
                self.runs += passes.saturating_sub(1);
                (Ok(text.clone()), settled.then_some(text))
            }
            Err(error) => (Err(error), None),
        };
        let settled = self.step(output)?;
        Ok(settled.or_else(|| again.and_then(|text| self.record(text))))
    }
}

pub(crate) fn settle(
    text: &str,
    mut format: impl FnMut(&str) -> Result<String>,
) -> Result<Settled> {
    match first(text, &mut format)? {
        Ok(first) => resume(text, first, format),
        Err(settled) => Ok(settled),
    }
}

pub(crate) fn settle_once(
    text: &str,
    format: impl FnMut(&str) -> Result<String>,
) -> Result<Settled> {
    let first = match first(text, format)? {
        Ok(first) => first,
        Err(settled) => return Ok(settled),
    };
    let mut passes = Passes::new(text);
    drop(passes.record(first.clone()));
    Ok(passes.record(first).unwrap_or(Settled::Never))
}

pub(crate) fn first(
    text: &str,
    mut format: impl FnMut(&str) -> Result<String>,
) -> Result<Result<String, Settled>> {
    match format(text) {
        Ok(first) if first == text => Ok(Err(Settled::Clean)),
        Ok(first) => Ok(Ok(first)),
        Err(error) => match error.downcast::<Left>() {
            Ok(Left(reason)) => Ok(Err(Settled::Left(reason))),
            Err(error) => LeftAlone::settled(error).map(Err),
        },
    }
}

pub(crate) fn unchecked(reason: &str) -> String {
    format!("the file {reason}, so it was not checked")
}

pub(crate) fn resume(
    text: &str,
    first: String,
    mut format: impl FnMut(&str) -> Result<String>,
) -> Result<Settled> {
    let mut passes = Passes::new(text);
    let mut settled = passes.record(first);
    loop {
        if let Some(settled) = settled {
            return Ok(settled);
        }
        let output = format(passes.latest());
        settled = passes.step(output)?;
    }
}

pub(crate) fn never() -> String {
    format!("still changes after {MAX_PASSES} runs of its formatter")
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::{Left, MAX_PASSES, Passes, Settled, settle, settle_once};
    use crate::tools::batches::Formatted;

    fn by(table: &[(&str, &str)], text: &str) -> (Option<String>, usize) {
        let mut runs = 0;
        let settled = settle(text, |text| {
            runs += 1;
            Ok(table
                .iter()
                .find(|(from, _)| *from == text)
                .map_or(text, |(_, to)| to)
                .to_owned())
        });
        let settled = match settled {
            Ok(Settled::Clean) => Some(text.to_owned()),
            Ok(Settled::Becomes { text, .. }) => Some(text),
            Ok(Settled::Never | Settled::LeftAlone(_) | Settled::Left(_)) => None,
            Err(error) => panic!("{error:#}"),
        };
        (settled, runs)
    }

    #[test]
    fn a_clean_text_takes_one_run() {
        assert_eq!(by(&[], "a"), (Some("a".to_owned()), 1));
    }

    #[test]
    fn a_text_that_settles_late_becomes_the_settled_text() {
        let table = [("a", "b"), ("b", "c"), ("c", "d")];
        for from in ["a", "b", "c", "d"] {
            assert_eq!(by(&table, from).0.as_deref(), Some("d"), "from {from}");
        }
    }

    #[test]
    fn every_text_that_reaches_a_cycle_becomes_the_same_member() {
        let table = [("start", "ccc"), ("ccc", "bb"), ("bb", "aa"), ("aa", "ccc")];
        for from in ["start", "ccc", "bb", "aa"] {
            assert_eq!(by(&table, from).0.as_deref(), Some("aa"), "from {from}");
        }
    }

    #[test]
    fn a_text_that_never_settles_is_given_up_after_the_cap() {
        let mut runs = 0;
        let settled = settle("", |text| {
            runs += 1;
            Ok(format!("{text}x"))
        });
        assert!(matches!(settled, Ok(Settled::Never)), "{settled:?}");
        assert_eq!(runs, MAX_PASSES);
    }

    fn two_runs_a_start(needed: usize) -> Settled {
        let run = |text: &str| "x".repeat((text.len() + 1).min(needed));
        let mut passes = Passes::new("");
        loop {
            let once = run(passes.latest());
            let twice = run(&once);
            let output = Formatted {
                settled: once == twice,
                passes: if once == twice { 1 } else { 2 },
                text: twice,
            };
            if let Some(settled) = passes.step_with(Ok(output)).unwrap() {
                return settled;
            }
        }
    }

    #[test]
    fn two_runs_in_one_start_are_given_up_as_late_as_two_starts() {
        for needed in 1..=MAX_PASSES + 4 {
            let alone = settle("", |text| Ok("x".repeat((text.len() + 1).min(needed))));
            let is_given_up = matches!(alone.unwrap(), Settled::Never);
            assert_eq!(is_given_up, needed >= MAX_PASSES, "{needed}");
            let together = matches!(two_runs_a_start(needed), Settled::Never);
            assert_eq!(together, is_given_up, "{needed}");
        }
    }

    #[test]
    fn a_text_its_formatter_leaves_alone_keeps_the_reason() {
        let settled = settle("a", |_| Err(Left("is odd".to_owned()).into()));
        assert_eq!(settled.unwrap(), Settled::Left("is odd".to_owned()));
        let failed = settle("a", |text| {
            if text == "a" {
                return Ok("b".to_owned());
            }
            Err(Left("is odd".to_owned()).into())
        });
        assert!(failed.is_err(), "{failed:?}");
    }

    #[test]
    fn a_formatter_that_settles_by_itself_runs_once() {
        for (text, becomes) in [("a", Some("b")), ("b", None)] {
            let mut runs = 0;
            let settled = settle_once(text, |_| {
                runs += 1;
                Ok("b".to_owned())
            });
            let output = match settled.unwrap() {
                Settled::Becomes { text, .. } => Some(text),
                other => {
                    assert_eq!(other, Settled::Clean);
                    None
                }
            };
            assert_eq!((output.as_deref(), runs), (becomes, 1));
        }
    }

    #[test]
    fn a_result_its_formatter_rejects_is_an_error() {
        let failed = settle("a", |text| {
            if text == "a" {
                return Ok("b".to_owned());
            }
            bail!("cannot parse")
        });
        assert_eq!(
            failed.map_err(|error| format!("{error:#}")),
            Err("its formatted text could not be formatted again: cannot parse".to_owned())
        );
    }
}
