/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::lines::Range;
use super::link::{Issue, Linked, Program, Symbol, SymbolKind, Target};
use super::names::scope_of;
use super::path::clean;
use super::unit::Unit;
use super::verify::{declared_twice, verify};
use crate::proto::check;

type Error = (usize, Range, String);

pub(super) struct Compiled<'s> {
    pub(super) known: &'s HashMap<String, usize>,
    pub(super) broken: &'s [bool],
    pub(super) unknown: bool,
}

pub(super) struct Compiler<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) links: &'p [Option<Linked<'a>>],
    pub(super) broken: &'p [bool],
    pub(super) issues: HashMap<usize, Vec<Error>>,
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

pub(super) fn import_key(path: &str) -> String {
    clean(&path.replace('\\', "/"))
}

impl Compiled<'_> {
    pub(super) fn targets(&self, unit: &Unit<'_>) -> Vec<Target> {
        unit.imports
            .iter()
            .map(|import| match self.known.get(&import_key(&import.path)) {
                Some(at) if self.broken.get(*at) == Some(&false) => Target::Unit(*at),
                Some(_) => Target::Unknown,
                None if self.unknown => Target::Unknown,
                None => Target::Missing,
            })
            .collect()
    }
}

impl Compiler<'_, '_> {
    fn reachable(&self, local: &[usize]) -> BTreeSet<usize> {
        let mut found: BTreeSet<usize> = local.iter().copied().collect();
        let mut waiting = local.to_vec();
        while let Some(at) = waiting.pop() {
            for target in self.program.targets.get(at).into_iter().flatten() {
                if let Target::Unit(next) = target
                    && found.insert(*next)
                {
                    waiting.push(*next);
                }
            }
        }
        found
    }

    fn unit(&self, at: usize) -> Vec<Error> {
        let (Some(unit), Some(false)) = (self.program.units.get(at), self.broken.get(at)) else {
            return Vec::new();
        };
        let mut issues = verify(self.program, self.links, at);
        if let Some(Some(linked)) = self.links.get(at) {
            issues.extend(linked.issues.iter().cloned());
        }
        issues.extend(check(unit.file).into_iter().map(|diagnostic| Issue {
            span: diagnostic.span,
            message: diagnostic.message,
            unit: None,
        }));
        issues
            .into_iter()
            .filter_map(|issue| {
                let at = issue.unit.unwrap_or(at);
                let lines = &self.program.units.get(at)?.lines;
                Some((at, lines.byte_range(issue.span), issue.message))
            })
            .collect()
    }

    pub(super) fn errors(&mut self, local: &[usize]) -> BTreeSet<Error> {
        let mut output = BTreeSet::new();
        for at in self.reachable(local) {
            if !self.issues.contains_key(&at) {
                let issues = self.unit(at);
                self.issues.insert(at, issues);
            }
            output.extend(self.issues.get(&at).into_iter().flatten().cloned());
        }
        self.cycles(local, &mut output);
        self.duplicates(local, &mut output);
        output
    }

    fn cycles(&self, local: &[usize], output: &mut BTreeSet<Error>) {
        let mut done: BTreeSet<usize> = BTreeSet::new();
        for start in local {
            let mut stack: Vec<(usize, usize)> = Vec::new();
            if done.insert(*start) {
                stack.push((*start, 0));
            }
            while let Some((at, next)) = stack.last_mut() {
                let target = self
                    .program
                    .targets
                    .get(*at)
                    .and_then(|targets| targets.get(*next));
                *next += 1;
                let Some(target) = target else {
                    stack.pop();
                    continue;
                };
                let Target::Unit(target) = target else {
                    continue;
                };
                if let Some((at, next)) = stack.iter().find(|(at, _)| at == target) {
                    output.extend(self.cycle(*at, next.saturating_sub(1)));
                } else if done.insert(*target) {
                    stack.push((*target, 0));
                }
            }
        }
    }

    fn cycle(&self, at: usize, import: usize) -> Option<Error> {
        let unit = self.program.units.get(at)?;
        let import = unit.imports.get(import)?;
        let path = super::names::quote(&import.path);
        let range = unit.lines.byte_range(import.decl.span(unit.tokens()));
        let text = format!("detected cyclic import while importing {path}");
        Some((at, range, text))
    }

    fn duplicates(&self, local: &[usize], output: &mut BTreeSet<Error>) {
        let local: BTreeSet<usize> = local.iter().copied().collect();
        let own = |name: &str| -> Vec<Symbol> {
            let mut found: BTreeMap<usize, Symbol> = BTreeMap::new();
            for symbol in self.program.symbol(name) {
                if symbol.kind != SymbolKind::Package && local.contains(&symbol.unit) {
                    let old = found.entry(symbol.unit).or_insert(symbol);
                    if (symbol.kind, symbol.at) < (old.kind, old.at) {
                        *old = symbol;
                    }
                }
            }
            let mut found: Vec<Symbol> = found.into_values().collect();
            found.sort_by_key(|symbol| self.program.units.get(symbol.unit).map(|unit| unit.path));
            found
        };
        for name in &self.program.repeated {
            let symbols = own(name);
            let Some(first) = symbols.first() else {
                continue;
            };
            if symbols.len() < 2 || own(scope_of(name)).len() > 1 {
                continue;
            }
            let unit = self.program.units.get(first.unit);
            if let (Some(unit), Some(span)) = (unit, self.program.definition(*first)) {
                let text = declared_twice(self.program, name, &symbols);
                output.insert((first.unit, unit.lines.byte_range(span), text));
            }
        }
    }
}
