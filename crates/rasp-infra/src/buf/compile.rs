/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeSet, HashMap};

use super::lines::Range;
use super::link::{Linked, Program, Target};
use super::path::clean;
use super::unit::Unit;

type Error = (usize, Range, String);

pub(super) struct Compiled<'s> {
    pub(super) known: &'s HashMap<String, usize>,
    pub(super) broken: &'s [bool],
    pub(super) unknown: bool,
}

pub(super) fn quick_imports(text: &str) -> Vec<String> {
    let Ok(file) = crate::proto::parse(text) else {
        return Vec::new();
    };
    Unit::new("", &file)
        .imports
        .into_iter()
        .map(|import| import.path)
        .collect()
}

impl Compiled<'_> {
    pub(super) fn targets(&self, unit: &Unit<'_>) -> Vec<Target> {
        unit.imports
            .iter()
            .map(|import| match self.known.get(&clean(&import.path)) {
                Some(at) if self.broken.get(*at) == Some(&false) => Target::Unit(*at),
                Some(_) => Target::Unknown,
                None if self.unknown => Target::Unknown,
                None => Target::Missing,
            })
            .collect()
    }
}

fn reachable(program: &Program<'_>, local: &[usize]) -> BTreeSet<usize> {
    let mut found: BTreeSet<usize> = local.iter().copied().collect();
    let mut waiting = local.to_vec();
    while let Some(at) = waiting.pop() {
        for target in program.targets.get(at).into_iter().flatten() {
            if let Target::Unit(next) = target
                && found.insert(*next)
            {
                waiting.push(*next);
            }
        }
    }
    found
}

pub(super) fn errors(
    program: &Program<'_>,
    links: &[Option<Linked<'_>>],
    local: &[usize],
) -> BTreeSet<Error> {
    let mut output = BTreeSet::new();
    for at in reachable(program, local) {
        let (Some(unit), Some(Some(linked))) = (program.units.get(at), links.get(at)) else {
            continue;
        };
        for issue in &linked.issues {
            output.insert((at, unit.lines.byte_range(issue.span), issue.message.clone()));
        }
    }
    output
}
