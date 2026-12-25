/*!
Finds the imports that rasp guessed and that can be the reason of an error.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::compile::{Clashes, Error, import_key, import_line};
use super::guess::{self, Loan, Reason, Unresolved};
use super::link::{Linked, Program, Target};
use super::load::Parsed;
use super::path::parent;
use crate::limit;

pub(super) struct Blame<'b, 'a> {
    program: &'b Program<'a>,
    links: &'b [Option<Linked<'a>>],
    needs: &'b [Vec<usize>],
    users: Vec<Vec<usize>>,
    loans: Vec<(usize, &'b Loan)>,
}

impl<'b, 'a> Blame<'b, 'a> {
    pub(super) fn new(
        program: &'b Program<'a>,
        links: &'b [Option<Linked<'a>>],
        needs: &'b [Vec<usize>],
        loans: &'b [Vec<Loan>],
    ) -> Self {
        let owned = loans.iter().enumerate();
        Self {
            program,
            links,
            needs,
            users: users(needs),
            loans: owned
                .flat_map(|(owner, loans)| loans.iter().map(move |loan| (owner, loan)))
                .collect(),
        }
    }

    fn takes_from(&self, user: usize, group: &HashSet<usize>) -> bool {
        let linked = self.links.get(user).and_then(Option::as_ref);
        linked.is_some_and(|linked| linked.reached.iter().any(|unit| group.contains(unit)))
    }

    fn fits(&self, owner: usize, loan: &Loan) -> bool {
        let candidate = self.program.units.get(loan.target);
        let package = candidate.map_or("", |unit| &unit.package);
        if !package.is_empty() && package.replace('.', "/") == parent(&loan.edge.1) {
            return true;
        }
        let (mut group, _) = self.program.public_imports(loan.target);
        group.insert(loan.target);
        if !loan.is_public {
            return self.takes_from(owner, &group);
        }
        let mut others = (0..self.links.len()).filter(|unit| !group.contains(unit));
        others.any(|user| self.takes_from(user, &group))
    }

    fn holding(&self, units: &BTreeSet<usize>) -> HashSet<usize> {
        let mut found: HashSet<usize> = units.iter().copied().collect();
        let mut waiting: Vec<usize> = units.iter().copied().collect();
        while let Some(at) = waiting.pop() {
            if limit::step() {
                break;
            }
            let users = self.users.get(at).into_iter().flatten();
            waiting.extend(users.filter(|user| found.insert(**user)));
        }
        found
    }

    fn seen_through(&self, at: usize) -> HashSet<usize> {
        let mut found = HashSet::new();
        for next in self.needs.get(at).into_iter().flatten() {
            found.insert(*next);
            found.extend(self.program.public_imports(*next).0);
        }
        found
    }

    pub(super) fn all(
        &self,
        errors: &BTreeSet<Error>,
        clashes: &Clashes,
        externals: &[&str],
    ) -> BTreeMap<guess::Error, Vec<usize>> {
        let mut output = BTreeMap::new();
        if self.loans.is_empty() {
            return output;
        }
        let mut wrong: HashMap<usize, bool> = HashMap::new();
        let mut known: HashMap<BTreeSet<usize>, Vec<usize>> = HashMap::new();
        for error in errors {
            let (at, range, message) = error;
            let mut units = clashes.get(error).cloned().unwrap_or_default();
            units.insert(*at);
            let blamed = known.entry(units).or_insert_with_key(|units| {
                let holding = self.holding(units);
                let mut through = HashSet::new();
                for at in units {
                    through.extend(self.seen_through(*at));
                }
                let loans = self.loans.iter().enumerate();
                let related = loans.filter(|(_, (owner, loan))| {
                    holding.contains(&loan.target)
                        || units.contains(owner)
                        || loan.is_public && through.contains(owner)
                });
                related
                    .filter(|(index, (owner, loan))| {
                        *wrong
                            .entry(*index)
                            .or_insert_with(|| !self.fits(*owner, loan))
                    })
                    .map(|(index, _)| index)
                    .collect()
            });
            let path = externals.get(*at).map_or("", |path| path).to_owned();
            output.insert((path, *range, message.clone()), blamed.clone());
        }
        output
    }
}

pub(super) fn users(needs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); needs.len()];
    for (user, needed) in needs.iter().enumerate() {
        for at in needed {
            if let Some(users) = users.get_mut(*at) {
                users.push(user);
            }
        }
    }
    users
}

type Open = [Vec<(usize, Unresolved)>];

fn misfit(needs: &[Vec<usize>], open: &Open, start: usize) -> Option<Unresolved> {
    let mut seen = BTreeSet::from([start]);
    let mut waiting = vec![start];
    while let Some(at) = waiting.pop() {
        if limit::step() {
            break;
        }
        let found = open.get(at).into_iter().flatten().map(|(_, found)| found);
        let mut found = found.filter(|found| matches!(found.reason, Reason::Misfit { .. }));
        if let Some(found) = found.next() {
            return Some(found.clone());
        }
        let next = needs.get(at).into_iter().flatten();
        waiting.extend(next.filter(|next| seen.insert(**next)));
    }
    None
}

fn unknown_public(program: &Program<'_>, open: &Open, start: usize) -> Option<Unresolved> {
    let [holder, index] = program.public_imports(start).1?;
    let mut found = open.get(holder)?.iter();
    let (_, found) = found.find(|(at, _)| *at == index)?;
    Some(found.clone())
}

pub(super) fn unresolved(
    program: &Program<'_>,
    parsed: &[Parsed<'_>],
    needs: &[Vec<usize>],
    open: Vec<Vec<(usize, Unresolved)>>,
) -> Vec<Unresolved> {
    let mut output = Vec::new();
    if open.iter().all(Vec::is_empty) {
        return output;
    }
    let is_misfit = |found: &(usize, Unresolved)| matches!(found.1.reason, Reason::Misfit { .. });
    let has_misfit = open.iter().flatten().any(is_misfit);
    let units = program.units.iter().zip(&program.targets).zip(parsed);
    for ((unit, targets), parsed) in units.filter(|(_, parsed)| !parsed.slot.is_hidden) {
        for (import, target) in unit.imports.iter().zip(targets) {
            let Target::Unit(target) = target else {
                continue;
            };
            let behind = unknown_public(program, &open, *target)
                .or_else(|| misfit(needs, &open, *target).filter(|_| has_misfit));
            output.extend(behind.map(|behind| Unresolved {
                path: parsed.slot.external.clone(),
                line: import_line(unit, import),
                import: import_key(&import.path),
                reason: Reason::Behind(Box::new(behind)),
            }));
        }
    }
    let named = open.into_iter().zip(parsed);
    let named = named.filter(|(_, parsed)| !parsed.slot.is_hidden);
    output.extend(named.flat_map(|(open, _)| open).map(|(_, found)| found));
    output
}
