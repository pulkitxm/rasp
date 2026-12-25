/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::eval::Evaluated;
use super::lines::Range;
use super::link::{Found, Issue, Linked, Program, Symbol, SymbolKind, Target};
use super::names::scope_of;
use super::path::{clean, parent};
use super::unit::{Unit, integer_of};
use super::verify::{Numbers, declared_twice, fields, is_set, verify};
use crate::limit;
use crate::proto::check;

type Error = (usize, Range, String);

struct Extendee {
    is_set: bool,
    fields: HashMap<i128, usize>,
}

impl Extendee {
    fn new(compiler: &Compiler<'_, '_>, owner: Symbol) -> Self {
        let unit = compiler.program.units.get(owner.unit);
        let linked = compiler.links.get(owner.unit).and_then(Option::as_ref);
        Self {
            is_set: unit
                .zip(linked)
                .is_some_and(|(unit, linked)| is_set(unit, &linked.options, owner.at)),
            fields: unit.map_or_default(|unit| fields(unit, owner.at)),
        }
    }
}

pub(super) struct Compiled<'s> {
    pub(super) known: &'s HashMap<String, usize>,
    pub(super) broken: &'s [Option<(Range, String)>],
    pub(super) unknown: bool,
}

pub(super) struct Compiler<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) links: &'p [Option<Linked<'a>>],
    pub(super) evaluated: &'p [Option<Evaluated>],
    pub(super) broken: &'p [Option<(Range, String)>],
    pub(super) externals: &'p [&'p str],
    pub(super) issues: HashMap<usize, Vec<Error>>,
    pub(super) is_guessed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place<'c> {
    Folder(&'c str),
    Importer(usize),
}

type Groups = Rc<BTreeSet<BTreeSet<usize>>>;

struct Places<'c, 'p, 'a> {
    compiler: &'c Compiler<'p, 'a>,
    local: &'c [usize],
    importers: OnceCell<HashMap<usize, Vec<usize>>>,
    groups: RefCell<HashMap<BTreeSet<usize>, Groups>>,
}

impl<'p> Places<'_, 'p, '_> {
    fn importers(&self) -> HashMap<usize, Vec<usize>> {
        let targets = self.local.iter().map(|at| {
            let targets = self.compiler.program.targets.get(*at);
            targets.into_iter().flatten()
        });
        let imported: HashSet<usize> = targets
            .flatten()
            .filter_map(|target| match target {
                Target::Unit(at) => Some(*at),
                Target::Missing | Target::Unknown => None,
            })
            .collect();
        let (inner, outer): (Vec<usize>, Vec<usize>) =
            self.local.iter().partition(|at| imported.contains(at));
        let mut importers: HashMap<usize, Vec<usize>> = HashMap::new();
        for importer in outer.into_iter().chain(inner) {
            if limit::look() {
                break;
            }
            if importers.contains_key(&importer) {
                continue;
            }
            for at in self.compiler.reachable(&[importer]) {
                importers.entry(at).or_default().push(importer);
            }
        }
        importers
    }

    fn of(&self, at: usize) -> impl Iterator<Item = Place<'p>> {
        let folder = self.compiler.externals.get(at).map(|path| parent(path));
        let importers = self.importers.get_or_init(|| self.importers()).get(&at);
        let importers = importers.into_iter().flatten();
        let importers = importers.map(|importer| Place::Importer(*importer));
        folder.map(Place::Folder).into_iter().chain(importers)
    }

    fn groups(&self, units: BTreeSet<usize>) -> Groups {
        if !self.compiler.is_guessed {
            return Rc::new(BTreeSet::from([units]));
        }
        if let Some(known) = self.groups.borrow().get(&units) {
            return Rc::clone(known);
        }
        let mut groups: BTreeMap<Place<'_>, BTreeSet<usize>> = BTreeMap::new();
        for unit in &units {
            for place in self.of(*unit) {
                groups.entry(place).or_default().insert(*unit);
            }
        }
        let groups: Groups = Rc::new(groups.into_values().collect());
        self.groups.borrow_mut().insert(units, Rc::clone(&groups));
        groups
    }

    fn shared<T: Copy>(&self, found: &[T], unit: impl Fn(&T) -> usize) -> Vec<Vec<T>> {
        if found.len() < 2 {
            return Vec::new();
        }
        let mut of_unit: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, item) in found.iter().enumerate() {
            of_unit.entry(unit(item)).or_default().push(index);
        }
        let groups = self.groups(of_unit.keys().copied().collect());
        let groups = groups.iter().map(|group| {
            let units = group.iter().filter_map(|unit| of_unit.get(unit));
            let mut indexes: Vec<usize> = units.flatten().copied().collect();
            indexes.sort_unstable();
            indexes
        });
        let shared = groups.filter(|indexes| indexes.len() > 1);
        let items = |indexes: Vec<usize>| {
            let items = indexes.into_iter().filter_map(|index| found.get(index));
            items.copied().collect()
        };
        shared.map(items).collect()
    }
}

pub(super) fn import_key(path: &str) -> String {
    clean(&path.replace('\\', "/"))
}

impl Compiled<'_> {
    pub(super) fn needs(&self, unit: &Unit<'_>) -> Vec<usize> {
        let imports = unit.imports.iter();
        imports
            .filter_map(|import| self.known.get(&import_key(&import.path)).copied())
            .collect()
    }

    pub(super) fn targets(&self, unit: &Unit<'_>) -> Vec<Target> {
        unit.imports
            .iter()
            .map(|import| match self.known.get(&import_key(&import.path)) {
                Some(at) if self.broken.get(*at) == Some(&None) => Target::Unit(*at),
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
        let (Some(unit), Some(broken)) = (self.program.units.get(at), self.broken.get(at)) else {
            return Vec::new();
        };
        if let Some((range, message)) = broken {
            return vec![(at, *range, message.clone())];
        }
        let mut issues = verify(self.program, self.links, self.evaluated, at);
        if let Some(Some(linked)) = self.links.get(at) {
            issues.extend(linked.issues.iter().cloned());
        }
        if let Some(Some(evaluated)) = self.evaluated.get(at) {
            issues.extend(evaluated.issues.iter().cloned());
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
        let reachable = self.reachable(local);
        let new = |at: &usize| !self.issues.contains_key(at);
        let new: Vec<usize> = reachable.iter().copied().filter(new).collect();
        let issues = limit::spread(
            self.program.bytes_of(&new),
            &new,
            |at| self.externals.get(*at).map_or("", |path| path),
            |_, at| {
                if limit::look() {
                    Vec::new()
                } else {
                    self.unit(*at)
                }
            },
        );
        self.issues.extend(new.into_iter().zip(issues));
        for at in reachable {
            output.extend(self.issues.get(&at).into_iter().flatten().cloned());
        }
        self.cycles(local, &mut output);
        let places = Places {
            compiler: self,
            local,
            importers: OnceCell::new(),
            groups: RefCell::default(),
        };
        self.duplicates(local, &places, &mut output);
        self.extensions(local, &places, &mut output);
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

    fn enclosing(&self, symbol: Symbol) -> String {
        let member = self.program.member(symbol);
        let unit = self.program.units.get(symbol.unit);
        let owner = member
            .and_then(|member| member.parent)
            .and_then(|at| unit?.types.get(at));
        owner.filter(|ty| ty.is_enum).map_or_else(
            || scope_of(self.program.full_name(symbol)).to_owned(),
            |ty| ty.full_name.clone(),
        )
    }

    fn extensions(
        &self,
        local: &[usize],
        places: &Places<'_, '_, '_>,
        output: &mut BTreeSet<Error>,
    ) {
        let units = &self.program.units;
        let mut order = local.to_vec();
        let mut seen: BTreeSet<usize> = local.iter().copied().collect();
        for at in local {
            for target in self.program.targets.get(*at).into_iter().flatten() {
                if let Target::Unit(next) = target
                    && seen.insert(*next)
                {
                    order.push(*next);
                }
            }
        }
        let mut taken: HashMap<(Found, i128), Vec<(usize, Range)>> = HashMap::new();
        for at in order {
            let (Some(unit), Some(Some(linked))) = (units.get(at), self.links.get(at)) else {
                continue;
            };
            let tokens = unit.tokens();
            for (extend, found) in unit.extends.iter().zip(&linked.extended) {
                let owner = match found {
                    Found::Symbol(symbol) => Some(*symbol),
                    Found::Missing | Found::Scalar(_) => None,
                    Found::Unknown => continue,
                };
                let extendee = owner.map(|owner| Extendee::new(self, owner));
                for member in &extend.members {
                    let value = unit.members.get(*member).and_then(|member| member.def);
                    let Some(value) = value.and_then(|def| def.value.as_ref()) else {
                        continue;
                    };
                    let Some(number) = integer_of(tokens, value) else {
                        continue;
                    };
                    let ours = extendee.as_ref();
                    if !Numbers::is_field(number, ours.is_some_and(|owner| owner.is_set))
                        || ours.is_some_and(|owner| owner.fields.contains_key(&number))
                    {
                        continue;
                    }
                    let range = unit.lines.byte_range(value.span(tokens));
                    taken.entry((*found, number)).or_default().push((at, range));
                }
            }
        }
        for ((_, number), users) in taken {
            for group in places.shared(&users, |(at, _)| *at) {
                for (at, range) in group.into_iter().skip(1) {
                    let text = format!("field number `{number}` used more than once");
                    output.insert((at, range, text));
                }
            }
        }
    }

    fn duplicates(
        &self,
        local: &[usize],
        places: &Places<'_, '_, '_>,
        output: &mut BTreeSet<Error>,
    ) {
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
            if limit::look() {
                return;
            }
            for symbols in places.shared(&own(name), |symbol| symbol.unit) {
                let Some(first) = symbols.first() else {
                    continue;
                };
                let units: BTreeSet<usize> = symbols.iter().map(|symbol| symbol.unit).collect();
                let outer = own(&self.enclosing(*first)).into_iter();
                if outer.filter(|outer| units.contains(&outer.unit)).count() > 1 {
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
}
