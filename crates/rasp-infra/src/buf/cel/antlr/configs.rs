/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::atn::{Atn, Kind};
use super::contexts::Contexts;

pub(super) const ALWAYS: u8 = u8::MAX;

#[derive(Debug, Clone, Copy)]
pub(super) struct Config {
    pub(super) state: usize,
    pub(super) alt: usize,
    pub(super) context: u32,
    pub(super) level: u8,
    pub(super) outer: usize,
    pub(super) suppressed: bool,
}

pub(super) type Key = (usize, usize, u32, u8, bool);

impl Config {
    pub(super) fn key(&self) -> Key {
        (
            self.state,
            self.alt,
            self.context,
            self.level,
            self.suppressed,
        )
    }

    pub(super) fn holds(&self, precedence: u8) -> bool {
        self.level >= precedence
    }
}

#[derive(Debug, Default)]
pub(super) struct Configs {
    pub(super) all: Vec<Config>,
    known: HashMap<(usize, usize, u8), usize>,
    pub(super) full: bool,
    pub(super) dips: bool,
}

impl Configs {
    pub(super) fn new(full: bool) -> Self {
        Self {
            full,
            ..Self::default()
        }
    }

    pub(super) fn add(&mut self, config: Config, contexts: &mut Contexts) {
        self.dips |= config.outer > 0;
        let key = (config.state, config.alt, config.level);
        let place = self
            .known
            .get(&key)
            .and_then(|index| self.all.get_mut(*index));
        let Some(found) = place else {
            self.known.insert(key, self.all.len());
            self.all.push(config);
            return;
        };
        found.context = contexts.merge(found.context, config.context, !self.full);
        found.outer = found.outer.max(config.outer);
        found.suppressed |= config.suppressed;
    }

    pub(super) fn semantic(&self) -> bool {
        self.all.iter().any(|config| config.level != ALWAYS)
    }

    pub(super) fn same(&self, other: &Self) -> bool {
        !self.all.is_empty()
            && self.dips == other.dips
            && self
                .all
                .iter()
                .map(Config::key)
                .eq(other.all.iter().map(Config::key))
    }
}

pub(super) fn in_stop(atn: &Atn, config: &Config) -> bool {
    atn.state(config.state)
        .is_some_and(|state| state.kind == Kind::RuleStop)
}

pub(super) fn unique_alt(configs: &[Config]) -> Option<usize> {
    let first = configs.first()?.alt;
    configs
        .iter()
        .all(|config| config.alt == first)
        .then_some(first)
}

pub(super) fn conflicts(configs: &[Config]) -> Vec<BTreeSet<usize>> {
    let mut groups: BTreeMap<(usize, u32), BTreeSet<usize>> = BTreeMap::new();
    for config in configs {
        groups
            .entry((config.state, config.context))
            .or_default()
            .insert(config.alt);
    }
    groups.into_values().collect()
}

pub(super) fn has_lone_state(configs: &[Config]) -> bool {
    let mut groups: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for config in configs {
        groups.entry(config.state).or_default().insert(config.alt);
    }
    groups.values().any(|alts| alts.len() == 1)
}

pub(super) fn single_viable(groups: &[BTreeSet<usize>]) -> Option<usize> {
    let mut firsts = groups.iter().filter_map(BTreeSet::first);
    let first = *firsts.next()?;
    firsts.all(|alt| *alt == first).then_some(first)
}
