/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::fmt::Write as _;

use super::rules::Rules;
use super::subject::{Report, Subject};
use crate::buf::names::quote;

fn quote_bytes(text: &[u8]) -> String {
    let mut output = String::new();
    for chunk in text.utf8_chunks() {
        let quoted = quote(chunk.valid());
        output.push_str(quoted.get(1..quoted.len() - 1).unwrap_or_default());
        for byte in chunk.invalid() {
            _ = write!(output, "\\x{byte:02x}");
        }
    }
    format!("\"{output}\"")
}

pub(super) fn constant(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    if let Some((number, _)) = rules.named("const")
        && rules.count() > 1
    {
        let rest = format!(
            "has {}, therefore other rules in {} are not applied and should be removed.",
            subject.rule(&[own, number]),
            subject.rule(&[own]),
        );
        subject.add(report, &[own, number], &rest);
    }
}

pub(super) fn ordered(
    subject: Subject<'_>,
    report: &mut Report,
    low: (&[i32], i128),
    high: (&[i32], i128),
) {
    for ((path, value), word, (other_path, other)) in [(low, "lower", high), (high, "higher", low)]
    {
        let rest = format!(
            "has value {value} for {}, which must be {word} than value {other} for {}.",
            subject.rule(path),
            subject.rule(other_path),
        );
        subject.add(report, path, &rest);
    }
}

pub(super) fn lengths(
    subject: Subject<'_>,
    report: &mut Report,
    rules: &Rules<'_>,
    own: i32,
    names: [&str; 3],
) {
    let [exact, least, most] = names;
    let read = |name: &str| Some((rules.named(name)?.0, rules.integer(name)?));
    if let Some((exact, _)) = read(exact) {
        for (number, _) in [least, most].into_iter().filter_map(read) {
            let rest = format!(
                "has {} and therefore, {} is redundant and should be removed.",
                subject.rule(&[own, exact]),
                subject.rule(&[own, number]),
            );
            subject.add(report, &[own, number], &rest);
        }
    }
    let (Some((low, minimum)), Some((high, maximum))) = (read(least), read(most)) else {
        return;
    };
    if minimum > maximum {
        let low = [own, low];
        let high = [own, high];
        ordered(subject, report, (&low, minimum), (&high, maximum));
    } else if minimum == maximum {
        let rest = format!(
            "has equal {} and {most}, use {}.{exact} instead.",
            subject.rule(&[own, low]),
            subject.rule(&[own]),
        );
        subject.add(report, &[own, low], &rest);
        subject.add(report, &[own, high], &rest);
    }
}

fn mixed_lengths(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    let path = |name: &str| rules.named(name).map(|(number, _)| [own, number]);
    if let (Some(low), Some(high), Some(length), Some(bytes)) = (
        path("min_len"),
        path("max_bytes"),
        rules.integer("min_len"),
        rules.integer("max_bytes"),
    ) && bytes < length
    {
        let why = format!(
            "A string with {length} UTF-8 characters has at least {length} bytes, which is higher than {bytes} bytes."
        );
        for (at, value, word, other, against) in [
            (low, length, "lower", bytes, high),
            (high, bytes, "higher", length, low),
        ] {
            let rest = format!(
                "has value {value} for {}, which must be {word} than value {other} for {}. {why}",
                subject.rule(&at),
                subject.rule(&against),
            );
            subject.add(report, &at, &rest);
        }
    }
    if let (Some(high), Some(low), Some(length), Some(bytes)) = (
        path("max_len"),
        path("min_bytes"),
        rules.integer("max_len"),
        rules.integer("min_bytes"),
    ) && length * 4 < bytes
    {
        let most = length * 4;
        for (at, value, other, against) in [(low, bytes, length, high), (high, length, bytes, low)]
        {
            let rest = format!(
                "has value {value} for {} but {other} for {}. A string with {length} UTF-8 characters has at most {most} bytes.",
                subject.rule(&at),
                subject.rule(&against),
            );
            subject.add(report, &at, &rest);
        }
    }
}

fn parts(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    let excluded = rules
        .text("not_contains")
        .map(|text| String::from_utf8_lossy(text).into_owned());
    for name in ["prefix", "suffix", "contains"] {
        let (Some((number, _)), Some(text)) = (rules.named(name), rules.text(name)) else {
            continue;
        };
        let path = [own, number];
        let rule = subject.rule(&path);
        let text = String::from_utf8_lossy(text).into_owned();
        let quoted = quote(&text);
        let characters = text.chars().count();
        let bytes = text.len();
        let over = |limit: &str, size: usize| {
            let limit = rules.integer(limit)?;
            i128::try_from(size)
                .is_ok_and(|size| size > limit)
                .then_some(limit)
        };
        if let Some(limit) = over("max_len", characters) {
            let rest = format!(
                "has a {rule} of length {characters}, exceeding its max_len ({limit}). It is impossible for a string to contain {quoted} while having less than or equal to {characters} UTF-8 characters."
            );
            subject.add(report, &path, &rest);
        }
        if let Some(limit) = over("max_bytes", bytes) {
            let rest = format!(
                "has a {rule} of {bytes} bytes, exceeding its max_bytes ({limit}). It is impossible for a string to contain {quoted} while having less than or equal to {bytes} bytes."
            );
            subject.add(report, &path, &rest);
        }
        if let Some(excluded) = excluded.as_ref().filter(|part| text.contains(*part)) {
            let part = quote(excluded);
            let rest = format!(
                "has a {rule} ({quoted}) containing its not_contains ({part}). It is impossible for a string to contain {quoted} without containing {part}."
            );
            subject.add(report, &path, &rest);
        }
    }
}

fn pattern(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    if let Some((number, _)) = rules.named("pattern")
        && let Some(text) = rules.text("pattern")
        && let Err(problem) = crate::buf::pattern::check(&String::from_utf8_lossy(text))
    {
        let path = [own, number];
        let rule = subject.rule(&path);
        let rest = format!("has a {rule} that fails to compile: {problem}.");
        subject.add(report, &path, &rest);
    }
}

pub(super) fn strings(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    constant(subject, report, rules, own);
    let characters = ["len", "min_len", "max_len"];
    let bytes = ["len_bytes", "min_bytes", "max_bytes"];
    lengths(subject, report, rules, own, characters);
    lengths(subject, report, rules, own, bytes);
    mixed_lengths(subject, report, rules, own);
    parts(subject, report, rules, own);
    pattern(subject, report, rules, own);
    if let Some((number, _)) = rules.named("strict")
        && !rules.flag("strict")
        && rules.integer("well_known_regex").unwrap_or_default() == 0
    {
        let strict = subject.rule(&[own, number]);
        let known = subject.rule(&[own, 24]);
        let rest = format!(
            "has {strict} without {known}. {strict} only applies to {known} and is invalid without it."
        );
        subject.add(report, &[own, number], &rest);
    }
}

pub(super) fn bytes(subject: Subject<'_>, report: &mut Report, rules: &Rules<'_>, own: i32) {
    constant(subject, report, rules, own);
    lengths(subject, report, rules, own, ["len", "min_len", "max_len"]);
    for name in ["prefix", "suffix", "contains"] {
        if let (Some((number, _)), Some(text), Some(limit)) = (
            rules.named(name),
            rules.text(name),
            rules.integer("max_len"),
        ) && i128::try_from(text.len()).is_ok_and(|size| size > limit)
        {
            let path = [own, number];
            let rest = format!(
                "has a {} of {} bytes, exceeding its max_len ({limit}). It is impossible to contain {} while having less than or equal to {limit} bytes.",
                subject.rule(&path),
                text.len(),
                quote_bytes(text),
            );
            subject.add(report, &path, &rest);
        }
    }
    pattern(subject, report, rules, own);
}
