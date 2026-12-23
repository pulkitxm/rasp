/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::names::quote;
use super::super::verify::{Numbers, reserved_name, tags};
use super::image::{At, Side};
use super::{Comparison, place};
use crate::limit;
use crate::proto::tree::Decl;

type Range = (i128, i128);

#[derive(Debug, Default)]
pub(super) struct Reserved {
    numbers: Vec<Range>,
    pub(super) names: Vec<String>,
}

fn merged(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_unstable();
    let mut output: Vec<Range> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match output.last_mut() {
            Some((_, last)) if start <= *last + 1 => *last = end.max(*last),
            _ => output.push((start, end)),
        }
    }
    output
}

fn missing((mut start, end): Range, held: &[Range]) -> Vec<Range> {
    let first = held.partition_point(|(_, last)| *last < start);
    let mut output = Vec::new();
    for (from, to) in held.iter().skip(first) {
        if *from > end || limit::step() {
            break;
        }
        if start < *from {
            output.push((start, from - 1));
        }
        start = to + 1;
    }
    if start <= end {
        output.push((start, end));
    }
    output
}

fn text((start, end): Range, max: i128) -> String {
    if start == end {
        format!("[{start}]")
    } else if end == max {
        format!("[{start},max]")
    } else {
        format!("[{start},{end}]")
    }
}

impl Reserved {
    pub(super) fn has(&self, number: i128) -> bool {
        let at = self.numbers.partition_point(|(_, last)| *last < number);
        self.numbers
            .get(at)
            .is_some_and(|(first, _)| *first <= number)
    }

    pub(super) fn names(&self, name: &str) -> bool {
        self.names
            .binary_search_by(|found| found.as_str().cmp(name))
            .is_ok()
    }
}

impl Side<'_> {
    fn ranges(&self, ty: At, extensions: bool) -> Vec<Range> {
        let Some(unit) = self.unit(ty.unit) else {
            return Vec::new();
        };
        tags(unit, ty.at, self.numbers(ty))
            .into_iter()
            .filter(|tags| tags.extensions == extensions)
            .map(|tags| (tags.first, tags.last))
            .collect()
    }

    fn reserved_names(&self, ty: At) -> Vec<String> {
        let Some((ty, tokens)) = self.ty(ty).zip(self.tokens(ty.unit)) else {
            return Vec::new();
        };
        if ty.map_field.is_some() {
            return Vec::new();
        }
        let mut names = Vec::new();
        for decl in ty.def.body.iter().flat_map(|body| &body.decls) {
            let Decl::Range(range) = decl else { continue };
            if range.is_reserved(tokens) {
                let items = range.ranges.iter();
                names.extend(items.filter_map(|item| reserved_name(tokens, &item.value)));
            }
        }
        names.sort();
        names.dedup();
        names
    }

    pub(super) fn reserved(&self, ty: At) -> Reserved {
        Reserved {
            numbers: merged(self.ranges(ty, false)),
            names: self.reserved_names(ty),
        }
    }
}

impl Comparison<'_, '_> {
    pub(super) fn ranges(&mut self, rule: &'static str, ty: At, old: At) {
        let extensions = rule == "EXTENSION_MESSAGE_NO_DELETE";
        let (new_side, old_side) = (self.new.side, self.old.side);
        let old_ranges = old_side.ranges(old, extensions);
        if old_ranges.is_empty() {
            return;
        }
        let held = merged(new_side.ranges(ty, extensions));
        let kind = if extensions { "extension" } else { "reserved" };
        let max = new_side.numbers(ty).max();
        let old_max = old_side.numbers(old).max();
        let owner = if new_side.numbers(ty) == Numbers::Enum {
            "enum"
        } else {
            "message"
        };
        let name = quote(new_side.ty(ty).map_or("", |ty| &ty.name));
        for range in old_ranges {
            let gone = missing(range, &held);
            if gone.is_empty() {
                continue;
            }
            let gone: Vec<String> = gone.into_iter().map(|gone| text(gone, max)).collect();
            let message = format!(
                "Previously present {kind} range \"{}\" on {owner} {name} is missing values: {} were removed.",
                text(range, old_max),
                gone.join(", ")
            );
            let place = place(ty, new_side.type_range(ty));
            self.add(rule, Some(place), Some(old.unit), message);
        }
    }

    pub(super) fn reserved_names(&mut self, rule: &'static str, ty: At, old: At, noun: &str) {
        let new_side = self.new.side;
        let names = new_side.reserved(ty);
        let owner = quote(new_side.ty(ty).map_or("", |ty| &ty.name));
        for name in self.old.side.reserved(old).names {
            if !names.names(&name) {
                let message = format!(
                    "Previously present reserved name {} on {noun} {owner} was deleted.",
                    quote(&name)
                );
                let place = place(ty, new_side.type_range(ty));
                self.add(rule, Some(place), Some(old.unit), message);
            }
        }
    }
}
