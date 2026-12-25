/*!
Finds the imports that rasp guessed and that can be the reason of an error.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, hash_map};

use super::compile::{Clashes, Error, import_key, import_line};
use super::eval::Evaluated;
use super::guess::{self, Loan, Reason, Unresolved};
use super::link::{Linked, Program, Target};
use super::load::Parsed;
use super::path::parent;
use crate::limit;

pub(super) struct Blame<'b, 'a> {
    program: &'b Program<'a>,
    needs: &'b [Vec<usize>],
    users: Vec<Vec<usize>>,
    takers: Vec<Vec<usize>>,
    loans: Vec<(usize, &'b Loan)>,
    owned: HashMap<usize, Vec<usize>>,
    into: HashMap<usize, Vec<usize>>,
}

impl<'b, 'a> Blame<'b, 'a> {
    pub(super) fn new(
        program: &'b Program<'a>,
        links: &[Option<Linked<'a>>],
        needs: &'b [Vec<usize>],
        loans: &'b [Vec<Loan>],
    ) -> Self {
        let mut blame = Self {
            program,
            needs,
            users: Vec::new(),
            takers: Vec::new(),
            loans: Vec::new(),
            owned: HashMap::new(),
            into: HashMap::new(),
        };
        for (owner, loan) in loans
            .iter()
            .enumerate()
            .flat_map(|(owner, loans)| loans.iter().map(move |loan| (owner, loan)))
        {
            let at = blame.loans.len();
            blame.loans.push((owner, loan));
            blame.owned.entry(owner).or_default().push(at);
            blame.into.entry(loan.target).or_default().push(at);
        }
        if !blame.loans.is_empty() {
            let reached = links.iter().map(|linked| {
                let linked = linked.as_ref();
                linked.map_or_default(|linked| linked.reached.iter().copied().collect())
            });
            blame.takers = users(&reached.collect::<Vec<Vec<usize>>>());
            blame.users = users(needs);
        }
        blame
    }

    fn fits(&self, owner: usize, loan: &Loan) -> bool {
        let candidate = self.program.units.get(loan.target);
        let package = candidate.map_or("", |unit| &unit.package);
        if !package.is_empty() && package.replace('.', "/") == parent(&loan.edge.1) {
            return true;
        }
        let (mut group, _) = self.program.public_imports(loan.target);
        group.insert(loan.target);
        let mut takers = group
            .iter()
            .flat_map(|at| self.takers.get(*at).into_iter().flatten());
        if loan.is_public {
            takers.any(|taker| !group.contains(taker))
        } else {
            takers.any(|taker| *taker == owner)
        }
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

    fn related(&self, units: &BTreeSet<usize>) -> BTreeSet<usize> {
        let of = |known: &HashMap<usize, Vec<usize>>, at: usize| {
            known.get(&at).cloned().unwrap_or_default()
        };
        let mut found = BTreeSet::new();
        for at in self.holding(units) {
            found.extend(of(&self.into, at));
        }
        for at in units {
            found.extend(of(&self.owned, *at));
            for next in self.needs.get(*at).into_iter().flatten() {
                let (mut through, _) = self.program.public_imports(*next);
                through.insert(*next);
                let owned = through.into_iter().flat_map(|at| of(&self.owned, at));
                found.extend(owned.filter(|loan| {
                    let loan = self.loans.get(*loan);
                    loan.is_some_and(|(_, loan)| loan.is_public)
                }));
            }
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
        let mut wrong: HashMap<usize, bool> = HashMap::new();
        let mut known: HashMap<BTreeSet<usize>, Vec<usize>> = HashMap::new();
        for error in errors {
            let (at, range, message) = error;
            let mut units = clashes.get(error).cloned().unwrap_or_default();
            units.insert(*at);
            let blamed = known.entry(units).or_insert_with_key(|units| {
                if self.loans.is_empty() {
                    return Vec::new();
                }
                let related = self.related(units).into_iter();
                related
                    .filter(|index| {
                        *wrong.entry(*index).or_insert_with(|| {
                            let loan = self.loans.get(*index);
                            loan.is_some_and(|(owner, loan)| !self.fits(*owner, loan))
                        })
                    })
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

pub(super) struct Unknowns<'u, 'a> {
    pub(super) program: &'u Program<'a>,
    pub(super) parsed: &'u [Parsed<'a>],
    pub(super) needs: &'u [Vec<usize>],
    pub(super) evaluated: &'u [Option<Evaluated>],
}

impl Unknowns<'_, '_> {
    fn misfits<'o>(&self, open: &'o Open) -> HashMap<usize, &'o Unresolved> {
        let mut found: HashMap<usize, &Unresolved> = HashMap::new();
        let mut waiting = VecDeque::new();
        let hidden = open.iter().zip(self.parsed).enumerate();
        for (at, (open, _)) in hidden.filter(|(_, (_, parsed))| parsed.slot.is_hidden) {
            let mut open = open.iter().map(|(_, open)| open);
            if let Some(open) = open.find(|open| matches!(open.reason, Reason::Misfit { .. })) {
                found.insert(at, open);
                waiting.push_back(at);
            }
        }
        if found.is_empty() {
            return found;
        }
        let users = users(self.needs);
        while let Some(at) = waiting.pop_front() {
            let Some(open) = found.get(&at).copied() else {
                continue;
            };
            for user in users.get(at).into_iter().flatten() {
                if let hash_map::Entry::Vacant(place) = found.entry(*user) {
                    place.insert(open);
                    waiting.push_back(*user);
                }
            }
        }
        found
    }

    fn unknown_public<'o>(&self, open: &'o Open, start: usize) -> Option<&'o Unresolved> {
        let [holder, index] = self.program.public_imports(start).1?;
        let mut found = open.get(holder)?.iter();
        let (_, found) = found.find(|(at, _)| *at == index)?;
        Some(found)
    }

    fn reachable(&self, start: usize) -> Vec<usize> {
        let mut seen = HashSet::from([start]);
        let mut order = vec![start];
        let mut next = 0;
        while let Some(at) = order.get(next) {
            if limit::step() {
                break;
            }
            next += 1;
            let needs = self.needs.get(*at).into_iter().flatten().copied();
            order.extend(needs.filter(|next| seen.insert(*next)).collect::<Vec<_>>());
        }
        order
    }

    fn in_options(&self, open: &Open, at: usize) -> Vec<(usize, Unresolved)> {
        let evaluated = self.evaluated.get(at).and_then(Option::as_ref);
        let holders = evaluated.into_iter().flat_map(|found| &found.unknown);
        let holders: Vec<usize> = holders.copied().filter(|holder| *holder != at).collect();
        if holders.is_empty() {
            return Vec::new();
        }
        let targets = self.needs.get(at).into_iter().flatten();
        let reached: Vec<(usize, HashSet<usize>)> = targets
            .map(|target| (*target, self.reachable(*target).into_iter().collect()))
            .collect();
        let named = holders.into_iter().filter_map(|holder| {
            let (target, _) = reached
                .iter()
                .find(|(_, reached)| reached.contains(&holder))?;
            let mut behind = self.reachable(holder).into_iter();
            let (_, behind) = behind.find_map(|at| open.get(at)?.first())?;
            Some((*target, behind.clone()))
        });
        named.collect()
    }

    pub(super) fn unresolved(&self, open: Vec<Vec<(usize, Unresolved)>>) -> Vec<Unresolved> {
        let mut output = Vec::new();
        if open.iter().all(Vec::is_empty) {
            return output;
        }
        let misfits = self.misfits(&open);
        let mut public: HashMap<usize, Option<&Unresolved>> = HashMap::new();
        let units = self.program.units.iter().zip(&self.program.targets);
        let units = units.zip(self.parsed).enumerate();
        for (at, ((unit, targets), parsed)) in
            units.filter(|(_, (_, parsed))| !parsed.slot.is_hidden)
        {
            let in_options = self.in_options(&open, at);
            for (import, target) in unit.imports.iter().zip(targets) {
                let Target::Unit(target) = target else {
                    continue;
                };
                let public = public
                    .entry(*target)
                    .or_insert_with(|| self.unknown_public(&open, *target));
                let behind = public.or_else(|| misfits.get(target).copied()).into_iter();
                let in_options = in_options.iter().filter(|(at, _)| at == target);
                for behind in behind.chain(in_options.map(|(_, behind)| behind)) {
                    output.push(Unresolved {
                        path: parsed.slot.external.clone(),
                        line: import_line(unit, import),
                        import: import_key(&import.path),
                        reason: Reason::Behind(Box::new(behind.clone())),
                    });
                }
            }
        }
        let named = open.into_iter().zip(self.parsed);
        let named = named.filter(|(_, parsed)| !parsed.slot.is_hidden);
        output.extend(named.flat_map(|(open, _)| open).map(|(_, found)| found));
        output.sort();
        output.dedup();
        output
    }
}
