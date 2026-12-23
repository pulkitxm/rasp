use std::collections::{HashMap, HashSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::assignments::is_assignment;

const STEPS: [Kind; 4] = [Kind::Inc, Kind::Dec, Kind::PostInc, Kind::PostDec];

pub(super) fn modified_control_variable(options: &mut Options<'_>) -> Check {
    let skips_each = options.flag("skipEnhancedForLoopVariable", false);
    Box::new(move |source, found| {
        let mut walk = Walk {
            source,
            skips_each,
            active: vec![HashMap::new()],
        };
        walk.run(found);
    })
}

enum Step {
    Enter(Ref),
    Leave(Ref),
}

struct Walk<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    skips_each: bool,
    active: Vec<HashMap<&'s str, usize>>,
}

impl<'s> Walk<'_, '_, 's> {
    fn run(&mut self, found: &mut Found<'_>) {
        let mut steps = vec![Step::Enter(self.source.tree.root())];
        while let Some(step) = steps.pop() {
            match step {
                Step::Leave(at) => self.leave(at),
                Step::Enter(at) => {
                    self.enter(at, found);
                    if self.is_body(at) || self.source.kind(at) == Kind::Objblock {
                        steps.push(Step::Leave(at));
                    }
                    let first = steps.len();
                    steps.extend(self.source.children(at).map(Step::Enter));
                    if let Some(added) = steps.get_mut(first..) {
                        added.reverse();
                    }
                }
            }
        }
    }

    fn enter(&mut self, at: Ref, found: &mut Found<'_>) {
        let kind = self.source.kind(at);
        self.change(at, |count| count + 1);
        if kind == Kind::Objblock {
            self.active.push(HashMap::new());
        } else if (STEPS.contains(&kind) || is_assignment(kind))
            && let Some(name) = first_name(self.source, at)
            && self.is_active(name)
        {
            let message = format!("The loop variable `{name}` changes in the loop body");
            found.node(self.source, at, message);
        }
    }

    fn leave(&mut self, at: Ref) {
        if self.source.kind(at) == Kind::Objblock {
            drop(self.active.pop());
        }
        self.change(at, |count| count.saturating_sub(1));
    }

    #[expect(
        clippy::iter_over_hash_type,
        reason = "the result does not depend on the order"
    )]
    fn change(&mut self, body: Ref, change: fn(usize) -> usize) {
        let names = self.controls(body);
        if let Some(active) = self.active.last_mut() {
            for name in names {
                let count = active.entry(name).or_default();
                *count = change(*count);
            }
        }
    }

    fn is_active(&self, name: &str) -> bool {
        let active = self.active.last().and_then(|active| active.get(name));
        active.is_some_and(|count| *count > 0)
    }

    fn is_body(&self, at: Ref) -> bool {
        self.source.parent_kind(at) == Some(Kind::LiteralFor)
            && self.source.is(self.source.previous(at), Kind::Rparen)
    }

    fn controls(&self, body: Ref) -> HashSet<&'s str> {
        let source = self.source;
        let Some(cycle) = source.parent(body).filter(|_| self.is_body(body)) else {
            return HashSet::new();
        };
        let each = source.child(cycle, Kind::ForEachClause);
        if let Some(each) = each {
            let variable = source.child(each, Kind::VariableDef);
            let names = variable.map(|variable| source.name(variable));
            return names.filter(|_| !self.skips_each).into_iter().collect();
        }
        let init = source.child(cycle, Kind::ForInit);
        let declared: HashSet<&str> = init
            .into_iter()
            .flat_map(|init| source.children(init))
            .filter(|at| source.kind(*at) == Kind::VariableDef)
            .map(|variable| source.name(variable))
            .collect();
        self.stepped(cycle)
            .filter(|name| declared.contains(name))
            .collect()
    }

    fn stepped(&self, cycle: Ref) -> impl Iterator<Item = &'s str> {
        let source = self.source;
        let steps = source
            .child(cycle, Kind::ForIterator)
            .and_then(|iterator| source.child(iterator, Kind::Elist));
        steps
            .into_iter()
            .flat_map(|list| source.children(list))
            .filter_map(|step| source.first(step))
            .filter(|step| {
                let kind = source.kind(*step);
                kind == Kind::Assign || STEPS.contains(&kind)
            })
            .filter_map(|step| first_name(source, step))
    }
}

fn first_name<'s>(source: &Source<'_, 's>, at: Ref) -> Option<&'s str> {
    let first = source.first(at)?;
    (source.kind(first) == Kind::Ident).then(|| source.text(first))
}
