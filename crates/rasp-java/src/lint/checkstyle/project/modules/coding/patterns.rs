use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::assignments::is_assignment;

const STEPS: [Kind; 4] = [Kind::Inc, Kind::Dec, Kind::PostInc, Kind::PostDec];

type Range = (u32, u32);

#[expect(
    clippy::iter_over_hash_type,
    reason = "the result does not depend on the order"
)]
pub(super) fn pattern_variable_assignment(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let writes = writes(source, |kind| is_assignment(kind) || STEPS.contains(&kind));
        let mut scopes = Scopes::new(source, Kind::Semi);
        let mut ranges: HashMap<&str, Vec<Range>> = HashMap::new();
        for variable in variables(source) {
            let name = source.name(variable);
            if writes.contains_key(name) {
                ranges.entry(name).or_default().extend(scopes.of(variable));
            }
        }
        for (name, mut ranges) in ranges {
            let Some(places) = writes.get(name) else {
                continue;
            };
            ranges.sort_unstable();
            let mut end = 0;
            for (from, to) in ranges {
                for at in between(places, (from.max(end), to)) {
                    let message = format!("The pattern variable `{name}` gets a new value");
                    found.token(*at, message);
                }
                end = end.max(to);
            }
        }
    })
}

pub(super) fn final_pattern_variable(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let writes = writes(source, is_assignment);
        let mut scopes = Scopes::new(source, Kind::EmptyStat);
        for variable in variables(source) {
            if source.has_modifier(variable, Kind::Final) {
                continue;
            }
            let name = source.name(variable);
            let is_written = writes.get(name).is_some_and(|writes| {
                let mut ranges = scopes.of(variable).into_iter();
                ranges.any(|range| !between(writes, range).is_empty())
            });
            if let Some(at) = source.child(variable, Kind::Ident)
                && !is_written
            {
                let message = format!("Declare the pattern variable `{name}` final");
                found.node(source, at, message);
            }
        }
    })
}

fn variables<'a>(source: &'a Source<'_, '_>) -> impl Iterator<Item = Ref> + 'a {
    source.all(Kind::PatternVariableDef).filter(|variable| {
        let mut above = source.tree.ancestors(*variable).map(|at| source.kind(at));
        above.find(|kind| !matches!(kind, Kind::RecordPatternDef | Kind::RecordPatternComponents))
            == Some(Kind::LiteralInstanceof)
    })
}

#[expect(
    clippy::iter_over_hash_type,
    reason = "the result does not depend on the order"
)]
fn writes<'s>(
    source: &Source<'_, 's>,
    counts: impl Fn(Kind) -> bool,
) -> HashMap<&'s str, Vec<u32>> {
    let mut writes: HashMap<&str, Vec<u32>> = HashMap::new();
    for at in source.tree.walk().filter(|at| counts(source.kind(*at))) {
        if let Some(target) = source.first(at)
            && source.kind(target) == Kind::Ident
        {
            let all = writes.entry(source.text(target)).or_default();
            all.push(source.start(target));
        }
    }
    for all in writes.values_mut() {
        all.sort_unstable();
    }
    writes
}

fn between(places: &[u32], (from, to): Range) -> &[u32] {
    let first = places.partition_point(|at| *at < from);
    let last = places.partition_point(|at| *at < to);
    places.get(first..last).unwrap_or_default()
}

struct Scopes<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    passed: Kind,
    ends: HashMap<Ref, u32>,
}

impl<'a, 'f, 's> Scopes<'a, 'f, 's> {
    fn new(source: &'a Source<'f, 's>, passed: Kind) -> Self {
        Self {
            source,
            passed,
            ends: HashMap::new(),
        }
    }

    fn of(&mut self, variable: Ref) -> Vec<Range> {
        let source = self.source;
        let owners = [Kind::LiteralIf, Kind::LiteralElse, Kind::Question];
        let Some(owner) = source.above(variable, &owners) else {
            return Vec::new();
        };
        if source.kind(owner) != Kind::LiteralIf {
            return vec![(source.leftmost(owner), self.end(owner))];
        }
        let body = source
            .child(owner, Kind::Rparen)
            .and_then(|close| source.next(close));
        let body = body.map(|body| (source.leftmost(body), self.end(body)));
        let after = (self.end(owner), self.end_of_run(owner));
        body.into_iter().chain([after]).collect()
    }

    fn end(&self, at: Ref) -> u32 {
        self.source
            .end(self.source.deep_last(at))
            .max(self.source.end(at))
    }

    fn end_of_run(&mut self, first: Ref) -> u32 {
        let mut run = vec![first];
        let mut at = first;
        while !self.ends.contains_key(&at)
            && let Some(next) = self.source.next(at)
            && self.passes(next)
        {
            run.push(next);
            at = next;
        }
        let end = self.ends.get(&at).copied().unwrap_or_else(|| self.end(at));
        self.ends.extend(run.into_iter().map(|at| (at, end)));
        end
    }

    fn passes(&self, at: Ref) -> bool {
        let kind = self.source.kind(at);
        matches!(kind, Kind::Expr | Kind::LiteralIf | Kind::LiteralReturn) || kind == self.passed
    }
}
