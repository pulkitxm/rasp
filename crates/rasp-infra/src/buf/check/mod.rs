/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod comment;
mod files;
mod import;
mod name;
mod rpc;
mod validate;

use std::collections::{BTreeMap, BTreeSet};

use super::cel::Engine;
use super::config::Lint;
use super::eval::Evaluated;
use super::features::Features;
use super::lines::Range;
use super::link::{Found, Linked, Program};
use super::locate::{Locations, Route};
use super::path::any_contains;
use super::rules::Selection;
use super::suppress::is_ignored;
use super::unit::Unit;
use crate::limit;

pub(super) struct Analysis<'p, 'a> {
    pub(super) at: usize,
    pub(super) unit: &'p Unit<'a>,
    pub(super) linked: &'p Linked<'a>,
    pub(super) locations: Locations,
    pub(super) features: &'p Features<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Hit {
    pub(super) unit: usize,
    pub(super) range: Range,
    pub(super) rule: &'static str,
    pub(super) message: String,
}

#[derive(Clone, Copy)]
pub(super) struct Scope<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) lint: &'p Lint,
    pub(super) externals: &'p [&'p str],
    pub(super) rules: &'p Selection,
    pub(super) links: &'p [Option<Linked<'a>>],
    pub(super) order: &'p [usize],
    pub(super) local: &'p BTreeSet<usize>,
}

pub(super) struct Checker<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) lint: &'p Lint,
    rules: &'p Selection,
    links: &'p [Option<Linked<'a>>],
    engine: Option<Engine>,
    local: &'p BTreeSet<usize>,
    hits: BTreeSet<Hit>,
    unchecked: BTreeSet<usize>,
    faults: BTreeMap<usize, (usize, String)>,
    built: BTreeSet<(usize, usize)>,
}

pub(super) struct Outcome {
    pub(super) hits: BTreeSet<Hit>,
    pub(super) unchecked: BTreeSet<usize>,
    pub(super) faults: BTreeMap<usize, (usize, String)>,
}

impl<'p, 'a> Scope<'p, 'a> {
    fn checker(self) -> Checker<'p, 'a> {
        Checker {
            program: self.program,
            lint: self.lint,
            rules: self.rules,
            links: self.links,
            engine: None,
            local: self.local,
            hits: BTreeSet::new(),
            unchecked: BTreeSet::new(),
            faults: BTreeMap::new(),
            built: BTreeSet::new(),
        }
    }

    fn file(self, at: usize) -> Option<(Analysis<'p, 'a>, BTreeSet<Hit>)> {
        let unit = self.program.units.get(at)?;
        let linked = self.links.get(at)?.as_ref()?;
        if limit::look() {
            return None;
        }
        let file = Analysis {
            at,
            unit,
            linked,
            locations: Locations::new(unit),
            features: &linked.features,
        };
        let mut checker = self.checker();
        checker.names(&file);
        checker.comments(&file);
        checker.methods(&file);
        checker.imports(&file);
        checker.file(&file);
        Some((file, checker.hits))
    }

    pub(super) fn run(self, evaluated: &'p [Option<Evaluated>]) -> Outcome {
        let path = |at: usize| self.externals.get(at).map_or("", |path| path);
        let results = limit::spread(
            self.program.bytes_of(self.order),
            self.order,
            |at| path(*at),
            |_, at| self.file(*at),
        );
        let mut checker = self.checker();
        let mut files = Vec::new();
        for (file, mut hits) in results.into_iter().flatten() {
            checker.hits.append(&mut hits);
            files.push(file);
        }
        for file in &files {
            limit::at(path(file.at));
            if limit::look() {
                break;
            }
            checker.validate(file, evaluated);
        }
        limit::at("");
        checker.unique_types(&files);
        checker.packages(&files);
        checker.cycles(&files);
        Outcome {
            hits: checker.hits,
            unchecked: checker.unchecked,
            faults: checker.faults,
        }
    }
}

impl<'p, 'a> Checker<'p, 'a> {
    fn on(&self, rule: &'static str) -> bool {
        self.rules.rules.contains(rule)
    }

    fn is_ignored_path(&self, path: &str, rule: &str) -> bool {
        any_contains(&self.lint.ignore, path)
            || self
                .rules
                .ignored
                .get(rule)
                .is_some_and(|paths| any_contains(paths, path))
    }

    fn add(
        &mut self,
        file: &Analysis<'p, 'a>,
        rule: &'static str,
        at: Option<&[i32]>,
        text: String,
    ) {
        if limit::step() || self.is_ignored_path(file.unit.path, rule) {
            return;
        }
        let found = at.and_then(|route| Some((route, file.locations.get(route)?)));
        if let Some((route, _)) = found
            && self.lint.comment_ignores
            && is_ignored(file, route, rule)
        {
            return;
        }
        self.hits.insert(Hit {
            unit: file.at,
            range: found.map_or(Range::FILE, |(_, location)| location.range),
            rule,
            message: text,
        });
    }

    fn named(&mut self, file: &Analysis<'p, 'a>, rule: &'static str, route: &[i32], text: String) {
        let name: Route = super::locate::extend(route, &[1]);
        let at = if file.locations.get(&name).is_some() {
            &name
        } else {
            route
        };
        self.add(file, rule, Some(at), text);
    }

    pub(super) fn type_name(&self, found: Option<&Found>) -> Option<&'p str> {
        match found? {
            Found::Symbol(symbol) => Some(self.program.full_name(*symbol)),
            Found::Scalar(_) | Found::Missing | Found::Unknown => None,
        }
    }
}
