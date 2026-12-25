/*!
Finds the imports that rasp guessed and that can be the reason of an error.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::compile::{Clashes, Error, import_key};
use super::guess::{self, Loan, Reason, Unresolved};
use super::link::{Linked, Program, Target};
use super::load::Parsed;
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

pub(super) fn unknown_in_public(program: &Program<'_>, parsed: &[Parsed<'_>]) -> Vec<Unresolved> {
    let mut output = Vec::new();
    let parsed_path = |at: usize| Some(parsed.get(at)?.slot.external.clone());
    let units = program.units.iter().zip(&program.targets).zip(parsed);
    for ((unit, targets), parsed) in units.filter(|(_, parsed)| !parsed.slot.is_hidden) {
        for (import, target) in unit.imports.iter().zip(targets) {
            let Target::Unit(target) = target else {
                continue;
            };
            let (_, Some([holder, index])) = program.public_imports(*target) else {
                continue;
            };
            let holding = program.units.get(holder);
            let unknown = holding.and_then(|unit| unit.imports.get(index));
            if let (Some(unknown), Some(holder)) = (unknown, parsed_path(holder)) {
                let range = unit.lines.byte_range(import.decl.span(unit.tokens()));
                output.push(Unresolved {
                    path: parsed.slot.external.clone(),
                    line: range.start_line,
                    import: import_key(&import.path),
                    reason: Reason::Public {
                        path: holder,
                        import: import_key(&unknown.path),
                    },
                });
            }
        }
    }
    output
}
