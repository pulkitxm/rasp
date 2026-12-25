/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::names::MOMENT;
use super::rules::Rules;
use super::subject::{Report, Subject};
use crate::buf::eval::Item;
use crate::buf::link::Program;

const SECOND: i128 = 1_000_000_000;
const LONGEST: i128 = 9_223_372_036_854_775_428;
const FIRST_MOMENT: i128 = -62_135_596_800;
const LAST_MOMENT: i128 = 253_402_300_799;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Value {
    Whole(i128),
    Float(f64),
    Moment(i128, i128),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Number,
    Duration,
    Timestamp,
}

fn moment(program: &Program<'_>, item: &Item) -> Option<(i128, i128)> {
    let Item::Message(message) = item else {
        return None;
    };
    let rules = Rules::new(program, message, MOMENT);
    let part = |name: &str| rules.integer(name).unwrap_or_default();
    Some((part("seconds"), part("nanos")))
}

fn show((seconds, nanos): (i128, i128)) -> String {
    let mut parts = Vec::new();
    if seconds != 0 {
        parts.push(format!("seconds:{seconds}"));
    }
    if nanos != 0 {
        parts.push(format!("nanos:{nanos}"));
    }
    parts.join(" ")
}

fn duration_problem(value: (i128, i128)) -> Option<String> {
    let (seconds, nanos) = value;
    let shown = show(value);
    if nanos <= -SECOND || nanos >= SECOND {
        return Some(format!(
            "duration ({shown}) must have nanos in the range 0 to 999999999"
        ));
    }
    if (seconds > 0 && nanos < 0) || (seconds < 0 && nanos > 0) {
        return Some(format!(
            "duration ({shown}) has seconds and nanos with different signs"
        ));
    }
    let total = seconds * SECOND + nanos;
    (total.abs() > LONGEST).then(|| {
        let least = show((-9_223_372_036, -854_775_428));
        let most = show((9_223_372_036, 854_775_428));
        format!("duration ({shown}) must be in the range {least} to {most}")
    })
}

fn timestamp_problem(value: (i128, i128)) -> Option<String> {
    let (seconds, nanos) = value;
    let shown = show(value);
    if seconds < FIRST_MOMENT {
        Some(format!("proto:\u{a0}timestamp ({shown}) before 0001-01-01"))
    } else if seconds > LAST_MOMENT {
        Some(format!("proto:\u{a0}timestamp ({shown}) after 9999-12-31"))
    } else if !(0..SECOND).contains(&nanos) {
        Some(format!(
            "proto:\u{a0}timestamp ({shown}) has out-of-range nanos"
        ))
    } else {
        None
    }
}

pub(super) struct Bounds<'b, 'a> {
    pub(super) program: &'b Program<'a>,
    pub(super) subject: Subject<'b>,
    pub(super) own: i32,
    pub(super) kind: Kind,
}

impl Bounds<'_, '_> {
    fn read(&self, report: &mut Report, rules: &Rules<'_>, name: &str) -> Option<(i32, Value)> {
        let (number, item) = rules.named(name)?;
        let value = match item {
            Item::Int(value) | Item::Enum(value) => Value::Whole(*value),
            Item::Float(value) => Value::Float(*value),
            item => {
                let value = moment(self.program, item)?;
                let problem = if self.kind == Kind::Duration {
                    duration_problem(value)
                } else {
                    timestamp_problem(value)
                };
                if let Some(problem) = problem {
                    let rule = self.subject.rule(&[self.own, number]);
                    let rest = format!("has an invalid {rule}: {problem}.");
                    self.subject.add(report, &[self.own, number], &rest);
                    return None;
                }
                Value::Moment(value.0, value.1)
            }
        };
        Some((number, value))
    }

    pub(super) fn check(&self, report: &mut Report, rules: &Rules<'_>) {
        let (subject, own) = (self.subject, self.own);
        if let Some((number, _)) = self.read(report, rules, "const")
            && rules.count() > 1
        {
            let rest = format!(
                "has {}, therefore other rules in {} are not applied and should be removed.",
                subject.rule(&[own, number]),
                subject.rule(&[own]),
            );
            subject.add(report, &[own, number], &rest);
        }
        let mut bound = |open: &str, closed: &str| {
            let open = self.read(report, rules, open).map(|bound| (bound, false));
            open.or_else(|| self.read(report, rules, closed).map(|bound| (bound, true)))
        };
        let lower = bound("gt", "gte");
        let upper = bound("lt", "lte");
        if let (Some(((low, least), low_closed)), Some(((high, most), high_closed))) =
            (lower, upper)
            && least == most
        {
            let (low, high) = ([own, low], [own, high]);
            let (first, second) = (subject.rule(&low), subject.rule(&high));
            let rest = if low_closed && high_closed {
                let all = subject.rule(&[own]);
                format!("has equal {first} and {second}, use {all}.const instead.")
            } else {
                format!("has equal {first} and {second}. All values are rejected by these checks.")
            };
            subject.add(report, &low, &rest);
            subject.add(report, &high, &rest);
        }
    }

    pub(super) fn not_a_number(&self, report: &mut Report, rules: &Rules<'_>) {
        let (subject, own) = (self.subject, self.own);
        let is_nan = |item: &Item| matches!(item, Item::Float(value) if value.is_nan());
        for name in ["const", "lt", "lte", "gt", "gte"] {
            if let Some((number, item)) = rules.named(name)
                && is_nan(item)
            {
                let rest = format!(
                    "has {} set to NaN. Comparisons with NaN are always false, so this rule can never be satisfied.",
                    subject.rule(&[own, number]),
                );
                subject.add(report, &[own, number], &rest);
            }
        }
        for (name, effect) in [("in", "can never match"), ("not_in", "has no effect")] {
            let Some((number, _)) = rules.named(name) else {
                continue;
            };
            for (index, _) in (0..)
                .zip(rules.items(number))
                .filter(|(_, item)| is_nan(item))
            {
                let rest = format!(
                    "has NaN in {}. Comparisons with NaN are always false, so this entry {effect}.",
                    subject.rule(&[own, number]),
                );
                subject.add(report, &[own, number, index], &rest);
            }
        }
    }

    pub(super) fn timestamps(&self, report: &mut Report, rules: &Rules<'_>) {
        let (subject, own) = (self.subject, self.own);
        if let (Some((before, Item::Bool(true))), Some((after, Item::Bool(true)))) =
            (rules.named("lt_now"), rules.named("gt_now"))
        {
            let (before, after) = ([own, before], [own, after]);
            let rest = format!(
                "has both {} and {}. A timestamp cannot be both before and after validation time.",
                subject.rule(&after),
                subject.rule(&before),
            );
            subject.add(report, &after, &rest);
            subject.add(report, &before, &rest);
        }
        let Some((number, item)) = rules.named("within") else {
            return;
        };
        let Some(value) = moment(self.program, item) else {
            return;
        };
        let rule = subject.rule(&[own, number]);
        if let Some(problem) = duration_problem(value) {
            let rest = format!("has an invalid {rule}: {problem}.");
            subject.add(report, &[own, number], &rest);
        } else if value.0 <= 0 && value.1 <= 0 {
            let rest = format!("must have a positive {rule} ({}).", show(value));
            subject.add(report, &[own, number], &rest);
        }
    }
}
