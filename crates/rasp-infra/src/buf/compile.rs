/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::blame::users;
use super::eval::Evaluated;
use super::guess::{Guess, Loan, Reason, Refused, Unresolved};
use super::lines::Range;
use super::link::{Found, Issue, Linked, Program, Symbol, SymbolKind, Target};
use super::load::Slot;
use super::names::scope_of;
use super::path::{base, clean, parent};
use super::unit::{ImportDecl, Unit, integer_of};
use super::verify::{Numbers, declared_twice, fields, is_set, verify};
use super::workspace::is_searched;
use crate::limit;
use crate::proto::check;

pub(super) type Error = (usize, Range, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Place<'p> {
    Anywhere,
    Folder(&'p str),
    Root(&'p str),
    SeenBy(usize),
}

pub(super) type Clashes = BTreeMap<Error, BTreeSet<usize>>;

struct Sources<'c, 'p, 'a> {
    compiler: &'c Compiler<'p, 'a>,
    users: Option<HashMap<usize, Vec<usize>>>,
}

impl Sources<'_, '_, '_> {
    fn dir(&self, at: usize) -> Option<&str> {
        self.compiler.externals.get(at).map(|path| parent(path))
    }

    fn root(&self, at: usize) -> Option<&str> {
        let unit = self.compiler.program.units.get(at)?;
        let mut dir = self.dir(at)?;
        if unit.package.is_empty() {
            return None;
        }
        for folder in unit.package.rsplit('.') {
            if base(dir) != folder {
                return None;
            }
            dir = parent(dir);
        }
        Some(dir)
    }

    fn places(&self, at: usize) -> Vec<Place<'_>> {
        let Some(users) = &self.users else {
            return vec![Place::Anywhere];
        };
        let folder = self.dir(at).map(Place::Folder);
        let root = self.root(at).map(Place::Root);
        let users = users.get(&at).into_iter().flatten();
        let users = users.map(|user| Place::SeenBy(*user));
        folder.into_iter().chain(root).chain(users).collect()
    }

    fn groups(&self, units: &[usize]) -> Vec<Vec<usize>> {
        let mut taken: HashMap<Place<'_>, usize> = HashMap::new();
        let mut leaders: Vec<usize> = (0..units.len()).collect();
        let leader = |leaders: &[usize], mut at: usize| {
            while let Some(next) = leaders.get(at).filter(|next| **next != at) {
                at = *next;
            }
            at
        };
        for (at, unit) in units.iter().enumerate() {
            for place in self.places(*unit) {
                if limit::step() {
                    break;
                }
                let other = *taken.entry(place).or_insert(at);
                let (left, right) = (leader(&leaders, other), leader(&leaders, at));
                if let Some(slot) = leaders.get_mut(left.max(right)) {
                    *slot = left.min(right);
                }
            }
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (at, unit) in units.iter().enumerate() {
            let group = groups.entry(leader(&leaders, at)).or_default();
            group.push(*unit);
        }
        groups
            .into_values()
            .filter(|group| group.len() > 1)
            .collect()
    }
}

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
    pub(super) guess: Option<(&'s Guess<'s>, &'s Refused)>,
    pub(super) several: &'s BTreeMap<String, Vec<String>>,
    pub(super) borrowed: &'s BTreeMap<String, String>,
}

pub(super) struct Compiler<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) links: &'p [Option<Linked<'a>>],
    pub(super) evaluated: &'p [Option<Evaluated>],
    pub(super) broken: &'p [Option<(Range, String)>],
    pub(super) externals: &'p [&'p str],
    pub(super) is_guessed: bool,
    pub(super) issues: HashMap<usize, Vec<Error>>,
}

pub(super) fn import_key(path: &str) -> String {
    clean(&path.replace('\\', "/"))
}

impl Compiled<'_> {
    fn refused(&self, slot: &Slot, key: &str) -> Option<&Reason> {
        let (_, refused) = self.guess.filter(|_| self.borrowed.contains_key(key))?;
        refused.get(&(slot.external.clone(), key.to_owned()))
    }

    fn unit_of(&self, slot: &Slot, key: &str) -> Option<usize> {
        let at = self.known.get(key).copied()?;
        self.refused(slot, key).is_none().then_some(at)
    }

    fn is_open(&self, slot: &Slot, key: &str) -> bool {
        self.unknown
            || self.guess.is_some_and(|(guess, _)| {
                is_searched(key)
                    && ((guess.build_adds_imports)(&slot.external)
                        || slot.is_borrowed
                        || self.several.contains_key(key)
                        || self.refused(slot, key).is_some())
            })
    }

    pub(super) fn needs(&self, unit: &Unit<'_>, slot: &Slot) -> Vec<usize> {
        let imports = unit.imports.iter();
        imports
            .filter_map(|import| self.unit_of(slot, &import_key(&import.path)))
            .collect()
    }

    pub(super) fn targets(&self, unit: &Unit<'_>, slot: &Slot) -> Vec<Target> {
        unit.imports
            .iter()
            .map(|import| {
                let key = import_key(&import.path);
                match self.unit_of(slot, &key) {
                    Some(at) if self.broken.get(at) == Some(&None) => Target::Unit(at),
                    Some(_) => Target::Unknown,
                    None if self.is_open(slot, &key) => Target::Unknown,
                    None => Target::Missing,
                }
            })
            .collect()
    }

    pub(super) fn loans(&self, unit: &Unit<'_>, slot: &Slot) -> Vec<Loan> {
        if self.borrowed.is_empty() {
            return Vec::new();
        }
        let loans = unit.imports.iter().filter_map(|import| {
            let key = import_key(&import.path);
            let candidate = self.borrowed.get(&key)?.clone();
            let target = self.unit_of(slot, &key)?;
            Some(Loan {
                edge: (slot.external.clone(), key),
                candidate,
                target,
                is_public: import.public,
            })
        });
        loans.collect()
    }

    pub(super) fn open(&self, unit: &Unit<'_>, slot: &Slot) -> Vec<(usize, Unresolved)> {
        if self.guess.is_none() {
            return Vec::new();
        }
        let imports = unit
            .imports
            .iter()
            .enumerate()
            .filter_map(|(index, import)| {
                let key = import_key(&import.path);
                if !is_searched(&key)
                    || self.unit_of(slot, &key).is_some()
                    || !self.is_open(slot, &key)
                {
                    return None;
                }
                let several = self.several.get(&key).cloned().map(Reason::Several);
                let reason = self.refused(slot, &key).cloned().or(several);
                let unresolved = Unresolved {
                    path: slot.external.clone(),
                    line: import_line(unit, import),
                    import: key,
                    reason: reason.unwrap_or(Reason::Absent),
                };
                Some((index, unresolved))
            });
        imports.collect()
    }
}

pub(super) fn import_line(unit: &Unit<'_>, import: &ImportDecl<'_>) -> usize {
    let span = import.decl.span(unit.tokens());
    unit.lines.byte_range(span).start_line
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

    fn importers(&self) -> Vec<Vec<usize>> {
        let units = self.program.targets.iter().map(|targets| {
            let units = targets.iter().filter_map(|target| match target {
                Target::Unit(at) => Some(*at),
                Target::Missing | Target::Unknown => None,
            });
            units.collect()
        });
        users(&units.collect::<Vec<Vec<usize>>>())
    }

    fn sharing_numbers(&self) -> HashSet<usize> {
        let mut first: HashMap<(Found, i128), usize> = HashMap::new();
        let mut shared = HashSet::new();
        for (at, unit) in self.program.units.iter().enumerate() {
            let linked = self.links.get(at).and_then(Option::as_ref);
            let extended = linked.into_iter().flat_map(|linked| &linked.extended);
            for (extend, found) in unit.extends.iter().zip(extended) {
                let members = extend.members.iter();
                let members = members.filter_map(|member| unit.members.get(*member)?.def);
                let values = members.filter_map(|def| def.value.as_ref());
                for number in values.filter_map(|value| integer_of(unit.tokens(), value)) {
                    let other = *first.entry((*found, number)).or_insert(at);
                    if other != at {
                        shared.extend([other, at]);
                    }
                }
            }
        }
        shared
    }

    fn sources(&self, local: &[usize]) -> Sources<'_, '_, '_> {
        let users = self.is_guessed.then(|| {
            let mut shared = self.sharing_numbers();
            for name in &self.program.repeated {
                shared.extend(self.program.symbol(name).map(|symbol| symbol.unit));
            }
            let mut seen_by: HashMap<usize, Vec<usize>> = HashMap::new();
            if shared.len() > 1 {
                let importers = self.importers();
                let is_local: HashSet<usize> = local.iter().copied().collect();
                for at in &shared {
                    let mut seen = HashSet::from([*at]);
                    let mut waiting = vec![*at];
                    while let Some(user) = waiting.pop() {
                        if limit::step() {
                            break;
                        }
                        if is_local.contains(&user) {
                            seen_by.entry(user).or_default().push(*at);
                        }
                        let next = importers.get(user).into_iter().flatten();
                        waiting.extend(next.filter(|next| seen.insert(**next)));
                    }
                }
            }
            let mut users: HashMap<usize, Vec<usize>> = HashMap::new();
            for (user, seen) in seen_by.into_iter().filter(|(_, seen)| seen.len() > 1) {
                for at in seen {
                    users.entry(at).or_default().push(user);
                }
            }
            users
        });
        Sources {
            compiler: self,
            users,
        }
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

    pub(super) fn errors(&mut self, local: &[usize], clashes: &mut Clashes) -> BTreeSet<Error> {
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
        let sources = self.sources(local);
        self.duplicates(local, &sources, clashes);
        self.extensions(local, &sources, clashes);
        output.extend(clashes.keys().cloned());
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

    fn extensions(&self, local: &[usize], sources: &Sources<'_, '_, '_>, clashes: &mut Clashes) {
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
        let mut taken: HashMap<(Found, i128), HashMap<Place<'_>, usize>> = HashMap::new();
        for at in order {
            if limit::step() {
                break;
            }
            let (Some(unit), Some(Some(linked))) = (units.get(at), self.links.get(at)) else {
                continue;
            };
            let tokens = unit.tokens();
            let places = sources.places(at);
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
                    let others = taken.entry((*found, number)).or_default();
                    let mut rivals = BTreeSet::new();
                    for place in &places {
                        rivals.extend(others.get(place).copied());
                        others.entry(*place).or_insert(at);
                    }
                    if !rivals.is_empty() {
                        let range = unit.lines.byte_range(value.span(tokens));
                        let text = format!("field number `{number}` used more than once");
                        clashes.entry((at, range, text)).or_default().extend(rivals);
                    }
                }
            }
        }
    }

    fn duplicates(&self, local: &[usize], sources: &Sources<'_, '_, '_>, clashes: &mut Clashes) {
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
        let mut known: HashMap<Vec<usize>, Vec<Vec<usize>>> = HashMap::new();
        let mut clash = |name: &str| -> Vec<Vec<Symbol>> {
            let found = own(name);
            let units: Vec<usize> = found.iter().map(|symbol| symbol.unit).collect();
            let groups = known
                .entry(units)
                .or_insert_with_key(|units| sources.groups(units));
            groups
                .iter()
                .map(|group| {
                    let group: HashSet<usize> = group.iter().copied().collect();
                    let symbols = found.iter().filter(|symbol| group.contains(&symbol.unit));
                    symbols.copied().collect()
                })
                .collect()
        };
        for name in &self.program.repeated {
            if limit::step() {
                break;
            }
            for symbols in clash(name) {
                let Some(first) = symbols.first() else {
                    continue;
                };
                let units: BTreeSet<usize> = symbols.iter().map(|symbol| symbol.unit).collect();
                let is_inside = |outer: &Vec<Symbol>| {
                    !self.is_guessed || outer.iter().any(|symbol| units.contains(&symbol.unit))
                };
                if clash(&self.enclosing(*first)).iter().any(is_inside) {
                    continue;
                }
                let unit = self.program.units.get(first.unit);
                if let (Some(unit), Some(span)) = (unit, self.program.definition(*first)) {
                    let text = declared_twice(self.program, name, &symbols);
                    let error = (first.unit, unit.lines.byte_range(span), text);
                    clashes.entry(error).or_default().extend(units);
                }
            }
        }
    }
}
